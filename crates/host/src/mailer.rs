//! Mengirim antrean email lewat SMTP perusahaan. Tanpa SMTP, atau di mode demo, email disimpan sebagai berkas .eml.

use crate::{Host, HostError, Mode, Result, Workspace};
use lettre::{
    message::Mailbox, transport::smtp::authentication::Credentials, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use store::{outbox, outbox::Mail, settings};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub from: String,
}

fn build(from: &str, mail: &Mail) -> std::result::Result<Message, String> {
    let parse = |a: &str| a.parse::<Mailbox>().map_err(|_| format!("Alamat email tidak valid: {a}"));
    Message::builder()
        .from(parse(from)?)
        .to(parse(&mail.address)?)
        .subject(&mail.subject)
        .body(mail.body.clone())
        .map_err(|e| e.to_string())
}

/// Port 465 memakai TLS langsung. Port lain wajib STARTTLS supaya kata sandi tidak terkirim terbuka.
fn transport(c: &Smtp, password: String) -> std::result::Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let relay = if c.port == 465 {
        AsyncSmtpTransport::<Tokio1Executor>::relay(&c.host)
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&c.host)
    };
    Ok(relay
        .map_err(|e| e.to_string())?
        .port(c.port)
        .credentials(Credentials::new(c.username.clone(), password))
        .timeout(Some(Duration::from_secs(20)))
        .build())
}

pub async fn test(c: &Smtp, password: String) -> Result<()> {
    match transport(c, password).map_err(HostError::Invalid)?.test_connection().await {
        Ok(true) => Ok(()),
        Ok(false) => crate::invalid("Server email tidak menjawab."),
        Err(e) => crate::invalid(format!("Server email menolak sambungan: {e}")),
    }
}

pub async fn flush(host: &Host, w: &Workspace) -> Result<usize> {
    let now = host.now().to_utc();
    let due = outbox::due(&w.db, now).await?;
    if due.is_empty() {
        return Ok(0);
    }
    let smtp: Option<Smtp> = settings::get(&w.db, "smtp").await?;
    let real = smtp.filter(|_| w.mode == Mode::Company);
    for mail in &due {
        let outcome = match &real {
            Some(c) => {
                let password = host.secrets().get("smtp").unwrap_or_default();
                match (build(&c.from, mail), transport(c, password)) {
                    (Ok(m), Ok(t)) => t.send(m).await.map(|_| "terkirim").map_err(|e| e.to_string()),
                    (Err(e), _) | (_, Err(e)) => Err(e),
                }
            }
            None => save(host, mail).map(|()| "disimpan"),
        };
        match outcome {
            Ok(status) => outbox::mark_done(&w.db, mail.id, status, now).await?,
            Err(e) => outbox::mark_failed(&w.db, mail, &e, now).await?,
        }
    }
    Ok(due.len())
}

fn save(host: &Host, mail: &Mail) -> std::result::Result<(), String> {
    let message = build("HRIS <hris@contoh.invalid>", mail)?;
    let dir = host.dir().join("email");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{:05}.eml", mail.id)), message.formatted()).map_err(|e| e.to_string())
}
