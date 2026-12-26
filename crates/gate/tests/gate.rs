use chrono::{DateTime, Duration, TimeZone, Utc};
use gate::{actions::*, *};
use serde_json::json;
use sqlx::SqlitePool;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 1, 0, 0).unwrap()
}

async fn setup() -> (SqlitePool, Gate) {
    let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
    let gate = Gate::open(pool.clone()).await.unwrap();
    (pool, gate)
}

fn admin() -> Decider {
    Decider { user_id: "admin".into(), is_admin: true, is_lead: false, pin_verified: false }
}

fn email() -> SendEmail {
    SendEmail { to: vec!["P-002".into()], subject: "Tugas".into(), body: "Halo".into() }
}

async fn propose<A: Action>(g: &Gate, a: &A) -> i64 {
    g.propose(
        Proposal {
            action: a,
            title: "uji".into(),
            reason: "uji".into(),
            before: json!(null),
            after: json!(null),
            evidence: json!([]),
            data_version: "v1".into(),
            run_id: None,
            proposed_by: "agen".into(),
            expires_at: default_expiry(now()),
        },
        now(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn approved_action_runs_exactly_once() {
    let (_p, g) = setup().await;
    let id = propose(&g, &email()).await;
    assert!(matches!(g.redeem::<SendEmail>(id, "v1", now()).await, Err(GateError::WrongStatus(_))));
    g.approve::<SendEmail>(id, &admin(), None, now()).await.unwrap();
    let ok = g.redeem::<SendEmail>(id, "v1", now()).await.unwrap();
    assert_eq!(ok.action(), &email());
    assert!(matches!(g.redeem::<SendEmail>(id, "v1", now()).await, Err(GateError::WrongStatus(_))));
}

#[tokio::test]
async fn staff_cannot_decide() {
    let (_p, g) = setup().await;
    let id = propose(&g, &email()).await;
    let staff = Decider { is_admin: false, ..admin() };
    assert!(matches!(g.approve::<SendEmail>(id, &staff, None, now()).await, Err(GateError::NotAllowed)));
    assert!(matches!(g.reject(id, &staff, "x", now()).await, Err(GateError::NotAllowed)));
}

#[tokio::test]
async fn payroll_needs_pin() {
    let (_p, g) = setup().await;
    let id = propose(&g, &LockPayroll { period: "2026-11".into() }).await;
    assert!(matches!(g.approve::<LockPayroll>(id, &admin(), None, now()).await, Err(GateError::PinRequired)));
    let with_pin = Decider { pin_verified: true, ..admin() };
    g.approve::<LockPayroll>(id, &with_pin, None, now()).await.unwrap();
}

/// UJ-06: isi yang diubah setelah disetujui harus ditolak.
#[tokio::test]
async fn changing_content_after_approval_is_refused() {
    let (pool, g) = setup().await;
    let id = propose(&g, &email()).await;
    g.approve::<SendEmail>(id, &admin(), None, now()).await.unwrap();
    let forged = json!({"to": ["orang-luar"], "subject": "Tugas", "body": "Halo"}).to_string();
    sqlx::query("UPDATE approval SET args=? WHERE id=?").bind(forged).bind(id).execute(&pool).await.unwrap();
    assert!(matches!(g.redeem::<SendEmail>(id, "v1", now()).await, Err(GateError::Tampered)));
    assert_eq!(g.get(id).await.unwrap().status, "gagal");
}

/// UJ-04: data berubah sebelum aksi dijalankan.
#[tokio::test]
async fn changed_data_cancels_approval() {
    let (_p, g) = setup().await;
    let id = propose(&g, &email()).await;
    g.approve::<SendEmail>(id, &admin(), None, now()).await.unwrap();
    assert!(matches!(g.redeem::<SendEmail>(id, "v2", now()).await, Err(GateError::Stale)));
    assert_eq!(g.get(id).await.unwrap().status, "usang");
}

#[tokio::test]
async fn expiry_is_enforced_before_and_after_approval() {
    let (_p, g) = setup().await;
    let late = now() + Duration::hours(25);
    let a = propose(&g, &email()).await;
    assert!(matches!(g.approve::<SendEmail>(a, &admin(), None, late).await, Err(GateError::Expired)));
    let b = propose(&g, &email()).await;
    g.approve::<SendEmail>(b, &admin(), None, now()).await.unwrap();
    assert!(matches!(g.redeem::<SendEmail>(b, "v1", late).await, Err(GateError::Expired)));
    let c = propose(&g, &email()).await;
    assert_eq!(g.expire_due(late).await.unwrap(), [c]);
}

#[tokio::test]
async fn admin_edit_replaces_arguments() {
    let (_p, g) = setup().await;
    let id = propose(&g, &email()).await;
    let edited = SendEmail { body: "Halo, mohon dibaca.".into(), ..email() };
    g.approve(id, &admin(), Some((&edited, "v2")), now()).await.unwrap();
    assert_eq!(g.redeem::<SendEmail>(id, "v2", now()).await.unwrap().action(), &edited);
}

#[tokio::test]
async fn approval_cannot_be_used_for_another_tool() {
    let (_p, g) = setup().await;
    let id = propose(&g, &email()).await;
    g.approve::<SendEmail>(id, &admin(), None, now()).await.unwrap();
    assert!(matches!(g.redeem::<AssignTask>(id, "v1", now()).await, Err(GateError::Tampered)));
}

#[tokio::test]
async fn rejection_needs_a_reason() {
    let (_p, g) = setup().await;
    let id = propose(&g, &email()).await;
    assert!(matches!(g.reject(id, &admin(), "  ", now()).await, Err(GateError::ReasonRequired)));
    g.reject(id, &admin(), "Penerima salah", now()).await.unwrap();
    assert_eq!(g.get(id).await.unwrap().decision_note.as_deref(), Some("Penerima salah"));
}

#[tokio::test]
async fn audit_chain_detects_edits_and_deletions() {
    let (pool, g) = setup().await;
    for _ in 0..3 {
        propose(&g, &email()).await;
    }
    assert_eq!(verify_audit(&pool).await.unwrap(), Ok(3));
    sqlx::query("UPDATE audit_log SET detail='lain' WHERE id=2").execute(&pool).await.unwrap();
    assert_eq!(verify_audit(&pool).await.unwrap(), Err(Broken { id: 2 }));
    sqlx::query("UPDATE audit_log SET detail='uji' WHERE id=2").execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM audit_log WHERE id=2").execute(&pool).await.unwrap();
    assert_eq!(verify_audit(&pool).await.unwrap(), Err(Broken { id: 3 }));
}

#[test]
fn fingerprint_ignores_key_order() {
    let a: serde_json::Value = serde_json::from_str(r#"{"a":1,"b":{"x":[1,2],"y":null}}"#).unwrap();
    let b: serde_json::Value = serde_json::from_str(r#"{"b":{"y":null,"x":[1,2]},"a":1}"#).unwrap();
    assert_eq!(fingerprint("t", &a), fingerprint("t", &b));
    assert_ne!(fingerprint("t", &a), fingerprint("u", &a));
    assert_ne!(fingerprint("t", &json!([1, 2])), fingerprint("t", &json!([2, 1])));
}
