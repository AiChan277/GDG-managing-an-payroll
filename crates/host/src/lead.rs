//! Metode khusus atasan/manager, selalu dibatasi ke unit atau bawahan langsungnya.

use crate::{
    admin::{waiting, Decision},
    arg, invalid,
    staff::ById,
    Host, HostError, Result, Session, Workspace,
};
use agent::{leave_flow, tools};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use gate::{
    actions::{AssignTask, ChangeShift, CorrectAttendance, SendEmail},
    Action,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashSet, sync::Arc};
use store::{leave, people, runs, schedule, tasks};

async fn unit_member_ids(db: &store::Db, unit: &str) -> Result<HashSet<String>> {
    Ok(people::all(db).await?.into_iter().filter(|e| e.unit == unit).map(|e| e.id).collect())
}

async fn is_in_unit(db: &store::Db, unit: &str, employee_id: &str) -> Result<bool> {
    Ok(people::get(db, employee_id).await.is_ok_and(|e| e.active && e.unit == unit))
}

async fn subordinate_lead_ids(db: &store::Db, lead_id: &str) -> Result<HashSet<String>> {
    let all = people::all(db).await?;
    let supervisors: HashSet<String> = all.iter().filter_map(|e| e.supervisor_id.clone()).collect();
    Ok(all
        .into_iter()
        .filter(|e| e.supervisor_id.as_deref() == Some(lead_id) && supervisors.contains(&e.id))
        .map(|e| e.id)
        .collect())
}

async fn can_review_leave(db: &store::Db, me: &Session, employee_id: &str) -> Result<bool> {
    if employee_id == me.employee_id {
        return Ok(false);
    }
    if is_in_unit(db, &me.unit, employee_id).await? {
        return Ok(true);
    }
    Ok(subordinate_lead_ids(db, &me.employee_id).await?.contains(employee_id))
}

async fn approval_unit(db: &store::Db, a: &gate::Approval) -> Result<Option<String>> {
    let emp_id = match a.tool.as_str() {
        AssignTask::TOOL => serde_json::from_value::<AssignTask>(a.args.clone()).ok().map(|x| x.from),
        ChangeShift::TOOL => serde_json::from_value::<ChangeShift>(a.args.clone()).ok().map(|x| x.employee_id),
        CorrectAttendance::TOOL => serde_json::from_value::<CorrectAttendance>(a.args.clone()).ok().map(|x| x.employee_id),
        SendEmail::TOOL => {
            if let Some(run_id) = a.run_id {
                let run = runs::get(db, run_id).await?;
                if run.kind == "izin" {
                    if let Some(leave_id) = run.state["leave_id"].as_i64() {
                        Some(leave::get(db, leave_id).await?.employee_id)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        }
        _ => None,
    };
    let Some(id) = emp_id else { return Ok(None) };
    Ok(people::get(db, &id).await.ok().map(|e| e.unit))
}

impl Host {
    pub(crate) async fn lead(self: &Arc<Self>, w: &Workspace, me: &Session, method: &str, params: &Value) -> Result<Value> {
        let (db, now) = (&w.db, self.now());
        match method {
            "leave.list" => {
                let ctx = self.ctx(w, &me.employee_id).await?;
                let mut out = Vec::new();
                for l in leave::list(db, None).await? {
                    if !can_review_leave(db, me, &l.employee_id).await? {
                        continue;
                    }
                    let impact = if l.status == "menunggu" { Some(leave_flow::impact(&ctx, &l).await?) } else { None };
                    out.push(json!({"leave": l, "impact": impact}));
                }
                Ok(json!(out))
            }
            "leave.impact" => {
                let l = leave::get(db, arg::<ById>(params)?.id).await?;
                if !can_review_leave(db, me, &l.employee_id).await? {
                    return Err(HostError::Forbidden);
                }
                let ctx = self.ctx(w, &me.employee_id).await?;
                Ok(json!(leave_flow::impact(&ctx, &l).await?))
            }
            "leave.decide" => {
                #[derive(Deserialize)]
                struct P {
                    id: i64,
                    approve: bool,
                    #[serde(default)]
                    note: String,
                }
                let p: P = arg(params)?;
                let existing = leave::get(db, p.id).await?;
                if !can_review_leave(db, me, &existing.employee_id).await? {
                    return Err(HostError::Forbidden);
                }
                let l = leave::decide(db, p.id, p.approve, &me.employee_id, &p.note, now.to_utc()).await?;
                let word = if p.approve { "izin_disetujui" } else { "izin_ditolak" };
                self.record(w, &me.employee_id, word, &format!("izin:{}", l.id), &p.note).await?;
                if p.approve {
                    let ctx = self.ctx(w, &me.employee_id).await?;
                    self.follow_up(ctx.model.is_some(), async move { leave_flow::start(&ctx, &l).await.map(|_| ()) }).await?;
                }
                Ok(Value::Null)
            }
            "approval.list" => {
                let sub_leads = subordinate_lead_ids(db, &me.employee_id).await?;
                let mut waiting_out = Vec::new();
                for a in w.gate.list(true, 100).await? {
                    if approval_unit(db, &a).await?.as_deref() == Some(me.unit.as_str()) {
                        waiting_out.push(a);
                    }
                }
                let mut recent_out = Vec::new();
                for a in w.gate.list(false, 40).await? {
                    let in_unit = approval_unit(db, &a).await?.as_deref() == Some(me.unit.as_str());
                    let by_sub_lead = a.decided_by.as_deref().is_some_and(|id| sub_leads.contains(id));
                    if in_unit || by_sub_lead {
                        recent_out.push(a);
                    }
                }
                Ok(json!({"waiting": waiting_out, "recent": recent_out}))
            }
            "approval.decide" => {
                let d: Decision = arg(params)?;
                let a = w.gate.get(d.id).await?;
                if approval_unit(db, &a).await?.as_deref() != Some(me.unit.as_str()) {
                    return Err(HostError::Forbidden);
                }
                self.decide(w, me, d).await
            }
            "schedule.week" => {
                #[derive(Deserialize)]
                struct P {
                    date: NaiveDate,
                }
                let (from, to) = schedule::week_of(arg::<P>(params)?.date);
                let unit_ids = unit_member_ids(db, &me.unit).await?;
                let shifts: Vec<_> = schedule::shifts(db).await?.into_iter().filter(|s| s.unit == me.unit).collect();
                let assignments: Vec<_> =
                    schedule::between(db, from, to).await?.into_iter().filter(|a| unit_ids.contains(&a.employee_id)).collect();
                let mut days_off = Vec::new();
                for id in &unit_ids {
                    for d in leave::days_off(db, id, from, to).await? {
                        days_off.push(json!({"employee_id": id, "date": d}));
                    }
                }
                Ok(json!({"from": from, "to": to, "shifts": shifts, "assignments": assignments, "leaves": days_off}))
            }
            "schedule.check" => {
                let change: ChangeShift = arg(params)?;
                if !is_in_unit(db, &me.unit, &change.employee_id).await? {
                    return Err(HostError::Forbidden);
                }
                if let Some(sid) = change.shift_id {
                    if !schedule::shifts(db).await?.iter().any(|s| s.id == sid && s.unit == me.unit) {
                        return Err(HostError::Forbidden);
                    }
                }
                Ok(json!(schedule::check(db, &change).await?))
            }
            "schedule.change" => {
                #[derive(Deserialize)]
                struct P {
                    change: ChangeShift,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = arg(params)?;
                if !is_in_unit(db, &me.unit, &p.change.employee_id).await? {
                    return Err(HostError::Forbidden);
                }
                if let Some(sid) = p.change.shift_id {
                    if !schedule::shifts(db).await?.iter().any(|s| s.id == sid && s.unit == me.unit) {
                        return Err(HostError::Forbidden);
                    }
                }
                let conflicts = schedule::check(db, &p.change).await?;
                if !conflicts.is_empty() && !p.confirm {
                    return Ok(json!({"saved": false, "conflicts": conflicts}));
                }
                let ctx = self.ctx(w, &me.employee_id).await?;
                let id = waiting(tools::propose_shift(&ctx, None, &p.change, "Diubah langsung oleh atasan.").await?)?;
                let by = self.decider(w, me, None).await?;
                let ok = self.direct::<ChangeShift>(w, &by, id, &schedule::version(db, &p.change).await?).await?;
                self.settle(w, id, schedule::apply(db, ok).await).await?;
                Ok(json!({"saved": true, "conflicts": conflicts}))
            }
            "shift.create" => {
                #[derive(Deserialize)]
                struct P {
                    name: String,
                    unit: String,
                    start: NaiveTime,
                    end: NaiveTime,
                    min_staff: i64,
                }
                let p: P = arg(params)?;
                if p.unit.trim() != me.unit {
                    return Err(HostError::Forbidden);
                }
                if p.name.trim().is_empty() || p.start == p.end || !(0..=500).contains(&p.min_staff) {
                    return invalid("Lengkapi nama, jam, dan jumlah minimum orang.");
                }
                sqlx::query("INSERT INTO shift (name, unit, start, end, min_staff) VALUES (?,?,?,?,?)")
                    .bind(p.name.trim())
                    .bind(&me.unit)
                    .bind(p.start)
                    .bind(p.end)
                    .bind(p.min_staff)
                    .execute(db)
                    .await
                    .map_err(store::StoreError::from)?;
                Ok(Value::Null)
            }
            "task.list" => {
                let members: Vec<_> = people::all(db).await?.into_iter().filter(|e| e.unit == me.unit).collect();
                let unit_ids: HashSet<_> = members.iter().map(|e| e.id.clone()).collect();
                let tasks: Vec<_> =
                    tasks::active(db, None).await?.into_iter().filter(|t| unit_ids.contains(&t.owner_id)).collect();
                let loads: std::collections::HashMap<_, _> =
                    tasks::loads(db).await?.into_iter().filter(|(id, _)| unit_ids.contains(id)).collect();
                let transfers: Vec<_> =
                    tasks::transfers(db, None, false).await?.into_iter().filter(|t| unit_ids.contains(&t.from_id)).collect();
                let capacities: std::collections::HashMap<_, _> =
                    members.into_iter().map(|e| (e.id, e.weekly_capacity)).collect();
                Ok(json!({"tasks": tasks, "loads": loads, "transfers": transfers, "capacities": capacities}))
            }
            "task.create" => {
                #[derive(Deserialize)]
                struct P {
                    title: String,
                    #[serde(default)]
                    description: String,
                    owner_id: String,
                    hours: f64,
                    complexity: i64,
                    required_skill: Option<String>,
                    due: DateTime<Utc>,
                }
                let p: P = arg(params)?;
                if !is_in_unit(db, &me.unit, &p.owner_id).await? {
                    return Err(HostError::Forbidden);
                }
                let new = tasks::NewTask {
                    title: &p.title,
                    description: &p.description,
                    owner_id: &p.owner_id,
                    hours: p.hours,
                    complexity: p.complexity,
                    required_skill: p.required_skill.as_deref(),
                    support_skills: &[],
                    due: p.due,
                };
                Ok(json!(tasks::create(db, &new).await?))
            }
            "task.candidates" => {
                let t = tasks::get(db, arg::<ById>(params)?.id).await?;
                if !is_in_unit(db, &me.unit, &t.owner_id).await? {
                    return Err(HostError::Forbidden);
                }
                Ok(json!(tasks::candidates(db, &t, None, now).await?))
            }
            "task.offer" => {
                #[derive(Deserialize)]
                struct P {
                    task_id: i64,
                    to: String,
                    #[serde(default)]
                    handover: String,
                    run_id: Option<i64>,
                }
                let p: P = arg(params)?;
                let task = tasks::get(db, p.task_id).await?;
                if !is_in_unit(db, &me.unit, &task.owner_id).await? {
                    return Err(HostError::Forbidden);
                }
                let handover = if p.handover.trim().is_empty() { task.progress.clone() } else { p.handover };
                let action = AssignTask { task_id: task.id, from: task.owner_id.clone(), to: p.to, score: None, handover };
                let ctx = self.ctx(w, &me.employee_id).await?;
                let id = waiting(tools::propose_assignment(&ctx, p.run_id, &action, &task, tools::MANUAL, json!([])).await?)?;
                let by = self.decider(w, me, None).await?;
                let ok = self.direct::<AssignTask>(w, &by, id, &tasks::version(db, &action).await?).await?;
                match p.run_id {
                    Some(run) => {
                        leave_flow::resolve_manually(&ctx, run, task.id).await?;
                        leave_flow::on_assignment(&ctx, run, ok).await?;
                    }
                    None => {
                        self.settle(w, id, tasks::offer(db, ok, None, None, now.to_utc()).await).await?;
                    }
                }
                Ok(Value::Null)
            }
            _ => Err(HostError::Forbidden),
        }
    }
}
