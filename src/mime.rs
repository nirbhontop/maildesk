use crate::model::{MailAttachment, MessageBody, MsgKey};
use crate::util::normalize_text;
use mailparse::{
    addrparse_header, dateparse, parse_headers, parse_mail, DispositionType, MailAddr,
    MailHeader, MailHeaderMap, ParsedMail, SingleInfo,
};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Debug, Default)]
pub struct HeaderInfo {
    pub subject: String,
    pub from_name: String,
    pub from_email: String,
    pub to: String,
    pub date_ts: i64,
    pub message_id: String,
}

fn single_addresses(list: &[MailAddr]) -> Vec<&SingleInfo> {
    let mut out = Vec::new();
    for item in list {
        match item {
            MailAddr::Single(info) => out.push(info),
            MailAddr::Group(group) => out.extend(group.addrs.iter()),
        }
    }
    out
}

fn format_single(info: &SingleInfo) -> String {
    match info.display_name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => format!("{name} <{}>", info.addr),
        _ => info.addr.clone(),
    }
}

fn addresses_from_header(headers: &[MailHeader<'_>], key: &str) -> Vec<SingleInfo> {
    let Some(header) = headers.get_first_header(key) else {
        return Vec::new();
    };
    match addrparse_header(header) {
        Ok(list) => single_addresses(&list).into_iter().cloned().collect(),
        Err(_) => Vec::new(),
    }
}

fn formatted_addresses(headers: &[MailHeader<'_>], key: &str) -> Vec<String> {
    addresses_from_header(headers, key)
        .iter()
        .map(format_single)
        .collect()
}

/// Parse only the message headers, for the message list.
pub fn parse_header_info(header_bytes: &[u8]) -> HeaderInfo {
    let (headers, _) = match parse_headers(header_bytes) {
        Ok(parsed) => parsed,
        Err(_) => return HeaderInfo::default(),
    };
    let subject = headers
        .get_first_value("Subject")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "(No subject)".to_string());
    let from = addresses_from_header(&headers, "From");
    let (from_name, from_email) = match from.first() {
        Some(info) => (
            info.display_name.clone().unwrap_or_default().trim().to_string(),
            info.addr.clone(),
        ),
        None => (String::new(), String::new()),
    };
    let to_list = formatted_addresses(&headers, "To");
    let to = to_list.join(", ");
    let date_ts = headers
        .get_first_value("Date")
        .and_then(|value| dateparse(&value).ok())
        .unwrap_or(0);
    let message_id = headers
        .get_first_value("Message-ID")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    HeaderInfo {
        subject,
        from_name,
        from_email,
        to,
        date_ts,
        message_id,
    }
}

fn html_has_remote_content(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("<img") || lower.contains("background=") || lower.contains("url(http")
}

fn strip_tags_fallback(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn html_to_text(html: &str) -> String {
    match html2text::from_read(html.as_bytes(), 96) {
        Ok(text) => normalize_text(&text),
        Err(_) => normalize_text(&strip_tags_fallback(html)),
    }
}

fn href_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)href\s*=\s*["'](https?://[^"']+)["']"#).expect("valid href regex"))
}

fn url_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"https?://[^\s<>"']+"#).expect("valid URL regex"))
}

fn clean_url(raw: &str) -> Option<String> {
    let decoded = raw.replace("&amp;", "&");
    let trimmed = decoded.trim().trim_end_matches(|c: char| {
        matches!(c, ')' | ']' | '}' | '.' | ',' | ';' | ':' | '\'' | '"')
    });
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        if trimmed.len() > 8 {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn extract_links(html: Option<&str>, plain: &str) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    let mut push = |candidate: &str| {
        if let Some(url) = clean_url(candidate) {
            if !links.iter().any(|existing| existing == &url) && links.len() < 30 {
                links.push(url);
            }
        }
    };
    if let Some(html) = html {
        for cap in href_regex().captures_iter(html) {
            if let Some(m) = cap.get(1) {
                push(m.as_str());
            }
        }
        let without_tags = strip_tags_fallback(html);
        for m in url_regex().find_iter(&without_tags) {
            push(m.as_str());
        }
    }
    for m in url_regex().find_iter(plain) {
        push(m.as_str());
    }
    links
}

fn find_body_parts<'a>(
    part: &'a ParsedMail<'a>,
    plain: &mut Option<String>,
    html: &mut Option<String>,
) {
    let ctype = part.ctype.mimetype.to_ascii_lowercase();
    if ctype.starts_with("multipart/") {
        for child in &part.subparts {
            find_body_parts(child, plain, html);
        }
        return;
    }
    let disposition = part.get_content_disposition();
    let has_filename = disposition
        .params
        .get("filename")
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || part
            .ctype
            .params
            .get("name")
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    if has_filename || matches!(disposition.disposition, DispositionType::Attachment) {
        return;
    }
    if ctype == "text/plain" && plain.is_none() {
        if let Ok(body) = part.get_body() {
            if !body.trim().is_empty() {
                *plain = Some(body);
            }
        }
    } else if ctype == "text/html" && html.is_none() {
        if let Ok(body) = part.get_body() {
            if !body.trim().is_empty() {
                *html = Some(body);
            }
        }
    }
}

fn collect_attachments(root: &ParsedMail<'_>) -> Vec<MailAttachment> {
    let mut out = Vec::new();
    for part in root.parts() {
        let ctype = part.ctype.mimetype.to_ascii_lowercase();
        if ctype.starts_with("multipart/") {
            continue;
        }
        let disposition = part.get_content_disposition();
        let filename = disposition
            .params
            .get("filename")
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .or_else(|| {
                part.ctype
                    .params
                    .get("name")
                    .filter(|s| !s.trim().is_empty())
                    .cloned()
            });
        let is_attachment = matches!(disposition.disposition, DispositionType::Attachment);
        if !is_attachment && filename.is_none() {
            continue;
        }
        let mut data = part.get_body_raw().unwrap_or_default();
        // MIME boundaries are preceded by CRLF; that line break is not part of the file.
        if data.ends_with(b"\r\n") {
            data.truncate(data.len() - 2);
        } else if data.ends_with(b"\n") {
            data.truncate(data.len() - 1);
        }
        let name = filename.unwrap_or_else(|| format!("attachment-{}", out.len() + 1));
        out.push(MailAttachment {
            name,
            mime: ctype,
            size: data.len(),
            data,
        });
    }
    out
}

/// Parse a full RFC 822 message into readable text and metadata. HTML is
/// converted to plain text locally. Remote content is never fetched.
pub fn parse_message(raw: &[u8], key: MsgKey) -> Result<MessageBody, String> {
    let mail = parse_mail(raw).map_err(|e| format!("Could not read this message: {e}"))?;
    let headers = &mail.headers;
    let subject = headers
        .get_first_value("Subject")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "(No subject)".to_string());
    let from = addresses_from_header(headers, "From");
    let (from_name, from_email) = match from.first() {
        Some(info) => (
            info.display_name.clone().unwrap_or_default().trim().to_string(),
            info.addr.clone(),
        ),
        None => (String::new(), String::new()),
    };
    let to = formatted_addresses(headers, "To");
    let cc = formatted_addresses(headers, "Cc");
    let date_ts = headers
        .get_first_value("Date")
        .and_then(|value| dateparse(&value).ok())
        .unwrap_or(0);
    let message_id = headers
        .get_first_value("Message-ID")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let references = headers
        .get_first_value("References")
        .map(|s| {
            s.split_whitespace()
                .filter(|part| !part.is_empty())
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let mut plain = None;
    let mut html = None;
    find_body_parts(&mail, &mut plain, &mut html);
    let attachments = collect_attachments(&mail);

    let html_only = plain.is_none() && html.is_some();
    let text = match (plain, html.as_deref()) {
        (Some(text), _) => normalize_text(&text),
        (None, Some(html)) => html_to_text(html),
        (None, None) => "(This message has no readable text body.)".to_string(),
    };
    let remote_content_blocked = html_only && html.as_deref().map(html_has_remote_content).unwrap_or(false);
    let links = extract_links(html.as_deref(), &text);

    Ok(MessageBody {
        key,
        subject,
        from_name,
        from_email,
        to,
        cc,
        date_ts,
        text,
        links,
        remote_content_blocked,
        attachments,
        message_id,
        references,
        html_only,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> MsgKey {
        MsgKey {
            account_id: "acct".into(),
            folder: "INBOX".into(),
            uid: 7,
        }
    }

    #[test]
    fn parses_headers_with_encoded_subject() {
        let raw = b"From: =?UTF-8?Q?Ada_Lovelace?= <ada@example.com>\r\n\
                    To: Grace Hopper <grace@example.com>, bob@example.com\r\n\
                    Subject: =?UTF-8?B?SGVsbG8gd29ybGQ=?=\r\n\
                    Date: Tue, 22 Dec 2026 10:30:00 +0000\r\n\
                    Message-ID: <abc@example.com>\r\n\r\n";
        let info = parse_header_info(raw);
        assert_eq!(info.subject, "Hello world");
        assert_eq!(info.from_name, "Ada Lovelace");
        assert_eq!(info.from_email, "ada@example.com");
        assert_eq!(info.to, "Grace Hopper <grace@example.com>, bob@example.com");
        assert_eq!(info.message_id, "<abc@example.com>");
        assert!(info.date_ts > 0);
    }

    #[test]
    fn parses_plain_message_with_reply_headers() {
        let raw = b"From: Ada <ada@example.com>\r\n\
                    To: Bob <bob@example.com>\r\n\
                    Cc: cat@example.com\r\n\
                    Subject: Hello\r\n\
                    Date: Mon, 21 Dec 2026 09:00:00 +0000\r\n\
                    Message-ID: <m2@example.com>\r\n\
                    References: <m1@example.com>\r\n\
                    In-Reply-To: <m1@example.com>\r\n\
                    Content-Type: text/plain; charset=utf-8\r\n\r\n\
                    Hi Bob,\r\n\r\nCheck https://example.com/docs.\r\n";
        let body = parse_message(raw, key()).unwrap();
        assert!(body.text.contains("Hi Bob"));
        assert_eq!(body.to, vec!["Bob <bob@example.com>"]);
        assert_eq!(body.cc, vec!["cat@example.com"]);
        assert_eq!(body.message_id.as_deref(), Some("<m2@example.com>"));
        assert_eq!(body.in_reply_to_header().as_deref(), Some("<m2@example.com>"));
        assert_eq!(
            body.references_header().as_deref(),
            Some("<m1@example.com> <m2@example.com>")
        );
        assert_eq!(body.links, vec!["https://example.com/docs"]);
        assert!(!body.html_only);
    }

    #[test]
    fn converts_html_newsletter_and_blocks_remote_images() {
        let raw = b"From: News <news@example.com>\r\n\
                    To: me@example.com\r\n\
                    Subject: Weekly\r\n\
                    MIME-Version: 1.0\r\n\
                    Content-Type: text/html; charset=utf-8\r\n\r\n\
                    <html><body><h1>Weekly news</h1><p>Read <a href=\"https://example.com/story?a=1&amp;b=2\">the story</a>.</p><img src=\"https://tracker.example/pixel.png\"></body></html>";
        let body = parse_message(raw, key()).unwrap();
        assert!(body.text.contains("Weekly news"));
        assert!(body.text.contains("the story"));
        assert!(body.html_only);
        assert!(body.remote_content_blocked);
        assert!(body.links.iter().any(|l| l == "https://example.com/story?a=1&b=2"));
    }

    #[test]
    fn extracts_attachments_from_multipart() {
        let raw = b"From: Ada <ada@example.com>\r\n\
                    To: Bob <bob@example.com>\r\n\
                    Subject: Report\r\n\
                    MIME-Version: 1.0\r\n\
                    Content-Type: multipart/mixed; boundary=\"BOUND\"\r\n\r\n\
                    --BOUND\r\n\
                    Content-Type: text/plain; charset=utf-8\r\n\r\n\
                    See attached.\r\n\
                    --BOUND\r\n\
                    Content-Type: text/plain; name=\"notes.txt\"\r\n\
                    Content-Disposition: attachment; filename=\"notes.txt\"\r\n\
                    Content-Transfer-Encoding: base64\r\n\r\n\
                    aGVsbG8gZmlsZQ==\r\n\
                    --BOUND--\r\n";
        let body = parse_message(raw, key()).unwrap();
        assert!(body.text.contains("See attached."));
        assert_eq!(body.attachments.len(), 1);
        assert_eq!(body.attachments[0].name, "notes.txt");
        assert_eq!(body.attachments[0].data, b"hello file");
    }
}
