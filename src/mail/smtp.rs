use crate::model::{Account, OutgoingMail, Security};
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::transport::smtp::SmtpTransport;
use lettre::{Message, Transport};
use std::time::Duration;

fn tls_domain(host: &str) -> String {
    if host == "127.0.0.1" || host == "::1" || host.eq_ignore_ascii_case("localhost") {
        "localhost".to_string()
    } else {
        host.to_string()
    }
}

fn parse_mailbox(raw: &str, label: &str) -> Result<Mailbox, String> {
    if !crate::model::looks_like_email(raw) {
        return Err(format!("{label} is not a valid email address: “{}”", raw.trim()));
    }
    raw.trim()
        .parse::<Mailbox>()
        .map_err(|_| format!("{label} is not a valid email address: “{}”", raw.trim()))
}

/// Build an RFC 5322 message. When `draft` is true and no recipient is set, the
/// account's own address is placed in the envelope only; lettre removes the Bcc
/// header from the formatted message, so the saved draft has no fake recipient.
pub fn build_message(account: &Account, mail: &OutgoingMail, draft: bool) -> Result<Message, String> {
    let from_name = account.name.trim();
    let from_raw = if from_name.is_empty() {
        account.email.clone()
    } else {
        format!("{from_name} <{}>", account.email)
    };
    let from = parse_mailbox(&from_raw, "Your account address")?;

    let mut to = Vec::new();
    for raw in &mail.to {
        to.push(parse_mailbox(raw, "A To address")?);
    }
    let mut cc = Vec::new();
    for raw in &mail.cc {
        cc.push(parse_mailbox(raw, "A Cc address")?);
    }
    let mut bcc = Vec::new();
    for raw in &mail.bcc {
        bcc.push(parse_mailbox(raw, "A Bcc address")?);
    }
    if to.is_empty() && cc.is_empty() && bcc.is_empty() {
        if draft {
            bcc.push(from.clone());
        } else {
            return Err("Add at least one recipient in To, Cc or Bcc.".to_string());
        }
    }

    let mut builder = Message::builder()
        .from(from)
        .subject(mail.subject.clone())
        .date_now()
        .message_id(None);
    for mailbox in to {
        builder = builder.to(mailbox);
    }
    for mailbox in cc {
        builder = builder.cc(mailbox);
    }
    for mailbox in bcc {
        builder = builder.bcc(mailbox);
    }
    if let Some(in_reply_to) = mail.in_reply_to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        builder = builder.in_reply_to(in_reply_to.to_string());
    }
    if let Some(references) = mail.references.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        builder = builder.references(references.to_string());
    }

    let text_part = SinglePart::builder()
        .header(ContentType::TEXT_PLAIN)
        .body(mail.body.clone());

    let message = if mail.attachments.is_empty() {
        builder.singlepart(text_part)
    } else {
        let mut multipart = MultiPart::mixed().singlepart(text_part);
        for path in &mail.attachments {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("Could not read attachment “{}”: {e}", path.display()))?;
            let filename = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "attachment".to_string());
            let guessed = mime_guess::from_path(path).first_or_octet_stream();
            let content_type = ContentType::parse(guessed.essence_str())
                .unwrap_or_else(|_| ContentType::parse("application/octet-stream").expect("static MIME type"));
            multipart = multipart.singlepart(
                Attachment::new(filename).body(bytes, content_type),
            );
        }
        builder.multipart(multipart)
    }
    .map_err(|e| format!("Could not build the message: {e}"))?;
    Ok(message)
}

pub fn draft_bytes(account: &Account, mail: &OutgoingMail) -> Result<Vec<u8>, String> {
    Ok(build_message(account, mail, true)?.formatted())
}

fn build_transport(
    account: &Account,
    secret: &str,
    oauth: bool,
) -> Result<SmtpTransport, String> {
    let host = account.smtp_host.trim();
    if host.is_empty() {
        return Err("No SMTP server is set for this account.".to_string());
    }
    let mut builder = SmtpTransport::builder_dangerous(host)
        .port(account.smtp_port)
        .timeout(Some(Duration::from_secs(35)));
    let tls_parameters = || -> Result<TlsParameters, String> {
        let mut tls_builder = TlsParameters::builder(tls_domain(host));
        if account.accept_invalid_certs {
            tls_builder = tls_builder
                .dangerous_accept_invalid_certs(true)
                .dangerous_accept_invalid_hostnames(true);
        }
        tls_builder
            .build_native()
            .map_err(|e| format!("Could not set up SMTP TLS: {e}"))
    };
    builder = match account.smtp_security {
        Security::Tls => builder.tls(Tls::Wrapper(tls_parameters()?)),
        Security::StartTls => builder.tls(Tls::Required(tls_parameters()?)),
        Security::None => builder.tls(Tls::None),
    };
    let credentials = Credentials::new(account.username.clone(), secret.to_string());
    builder = builder.credentials(credentials);
    if oauth {
        builder = builder.authentication(vec![Mechanism::Xoauth2]);
    }
    Ok(builder.build())
}

fn friendly_send_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    let short = if error.chars().count() > 300 {
        let mut cut: String = error.chars().take(300).collect();
        cut.push('…');
        cut
    } else {
        error.to_string()
    };
    if lower.contains("authentication") || lower.contains("credentials") {
        format!("SMTP sign-in was refused: {short}. Check your app password or sign in again.")
    } else if lower.contains("certificate") || lower.contains("tls") {
        format!("SMTP TLS failed: {short}")
    } else {
        format!("The mail server refused the message: {short}")
    }
}

/// Send a message through SMTP and return the raw RFC 822 bytes for the Sent copy.
pub fn send(
    account: &Account,
    secret: &str,
    oauth: bool,
    mail: &OutgoingMail,
) -> Result<Vec<u8>, String> {
    let message = build_message(account, mail, false)?;
    let raw = message.formatted();
    let transport = build_transport(account, secret, oauth)?;
    transport
        .send(&message)
        .map_err(|e| friendly_send_error(&e.to_string()))?;
    Ok(raw)
}

pub fn folder_label(account: &Account) -> String {
    account.email.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mime::parse_message;
    use crate::model::{AuthMethod, MsgKey, Provider};

    fn account() -> Account {
        Account {
            id: "acct".into(),
            name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
            provider: Provider::Custom,
            imap_host: "imap.example.com".into(),
            imap_port: 993,
            imap_security: Security::Tls,
            smtp_host: "smtp.example.com".into(),
            smtp_port: 587,
            smtp_security: Security::StartTls,
            username: "ada@example.com".into(),
            auth: AuthMethod::Password {
                password: "secret".into(),
            },
            accept_invalid_certs: false,
            demo: false,
        }
    }

    fn mail() -> OutgoingMail {
        OutgoingMail {
            account_id: "acct".into(),
            to: vec!["Bob <bob@example.com>".into()],
            cc: vec!["cat@example.com".into()],
            bcc: vec!["hidden@example.com".into()],
            subject: "Hello from Maildesk".into(),
            body: "Hi Bob,\n\nThis is a test.".into(),
            attachments: Vec::new(),
            in_reply_to: Some("<m1@example.com>".into()),
            references: Some("<m0@example.com> <m1@example.com>".into()),
        }
    }

    fn key() -> MsgKey {
        MsgKey {
            account_id: "acct".into(),
            folder: "Sent".into(),
            uid: 1,
        }
    }

    #[test]
    fn builds_a_reply_with_headers_and_no_bcc_header() {
        let raw = build_message(&account(), &mail(), false).unwrap().formatted();
        let text = String::from_utf8_lossy(&raw);
        assert!(text.contains("In-Reply-To: <m1@example.com>"));
        assert!(text.contains("References: <m0@example.com> <m1@example.com>"));
        assert!(!text.to_ascii_lowercase().contains("\r\nbcc:"));
        let parsed = parse_message(&raw, key()).unwrap();
        assert_eq!(parsed.subject, "Hello from Maildesk");
        assert_eq!(parsed.from_email, "ada@example.com");
        assert!(parsed.to.iter().any(|a| a.contains("bob@example.com")));
        assert!(parsed.cc.iter().any(|a| a.contains("cat@example.com")));
        assert!(parsed.text.contains("This is a test."));
        assert!(parsed.message_id.is_some());
        assert_eq!(parsed.in_reply_to_header(), parsed.message_id.clone());
    }

    #[test]
    fn builds_attachments() {
        let dir = std::env::temp_dir().join(format!("maildesk-smtp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notes.txt");
        std::fs::write(&file, b"attachment body").unwrap();
        let mut m = mail();
        m.attachments.push(file);
        let raw = build_message(&account(), &m, false).unwrap().formatted();
        let parsed = parse_message(&raw, key()).unwrap();
        assert_eq!(parsed.attachments.len(), 1);
        assert_eq!(parsed.attachments[0].name, "notes.txt");
        assert_eq!(parsed.attachments[0].data, b"attachment body");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn draft_without_recipients_saves_without_fake_bcc() {
        let mut m = mail();
        m.to.clear();
        m.cc.clear();
        m.bcc.clear();
        m.subject = "Unfinished thought".into();
        let raw = draft_bytes(&account(), &m).unwrap();
        let text = String::from_utf8_lossy(&raw);
        assert!(!text.to_ascii_lowercase().contains("\r\nbcc:"));
        let parsed = parse_message(&raw, key()).unwrap();
        assert_eq!(parsed.subject, "Unfinished thought");
        assert!(parsed.to.is_empty());
        assert!(parsed.text.contains("This is a test."));
    }

    #[test]
    fn send_requires_a_recipient() {
        let mut m = mail();
        m.to.clear();
        m.cc.clear();
        m.bcc.clear();
        assert!(build_message(&account(), &m, false).is_err());
    }

    #[test]
    fn rejects_invalid_addresses() {
        let mut m = mail();
        m.to = vec!["not-an-address".into()];
        assert!(build_message(&account(), &m, false).is_err());
    }
}
