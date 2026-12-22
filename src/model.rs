use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Provider metadata and defaults
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    Tls,
    StartTls,
    None,
}

impl Security {
    pub const ALL: [Security; 3] = [Security::Tls, Security::StartTls, Security::None];

    pub fn label(self) -> &'static str {
        match self {
            Security::Tls => "SSL/TLS",
            Security::StartTls => "STARTTLS",
            Security::None => "None (local only)",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Google,
    Microsoft,
    Proton,
    ICloud,
    Yahoo,
    Fastmail,
    Custom,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum OAuthProvider {
    Google,
    Microsoft,
}

impl Provider {
    pub const ALL: [Provider; 7] = [
        Provider::Google,
        Provider::Microsoft,
        Provider::Proton,
        Provider::ICloud,
        Provider::Yahoo,
        Provider::Fastmail,
        Provider::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Provider::Google => "Google / Gmail",
            Provider::Microsoft => "Outlook / Microsoft 365",
            Provider::Proton => "Proton Mail",
            Provider::ICloud => "iCloud Mail",
            Provider::Yahoo => "Yahoo Mail",
            Provider::Fastmail => "Fastmail",
            Provider::Custom => "Other IMAP / SMTP",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Provider::Google => "Google",
            Provider::Microsoft => "Outlook",
            Provider::Proton => "Proton",
            Provider::ICloud => "iCloud",
            Provider::Yahoo => "Yahoo",
            Provider::Fastmail => "Fastmail",
            Provider::Custom => "Other",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Provider::Google => "Gmail with OAuth or an app password",
            Provider::Microsoft => "Outlook.com, Hotmail, Live and work accounts",
            Provider::Proton => "Through the Proton Mail Bridge on this PC",
            Provider::ICloud => "Apple iCloud Mail with an app password",
            Provider::Yahoo => "Yahoo Mail with an app password",
            Provider::Fastmail => "Fastmail with an app password",
            Provider::Custom => "Any server that supports IMAP and SMTP",
        }
    }

    pub fn initial(self) -> &'static str {
        match self {
            Provider::Google => "G",
            Provider::Microsoft => "O",
            Provider::Proton => "P",
            Provider::ICloud => "i",
            Provider::Yahoo => "Y",
            Provider::Fastmail => "F",
            Provider::Custom => "@",
        }
    }

    pub fn oauth_provider(self) -> Option<OAuthProvider> {
        match self {
            Provider::Google => Some(OAuthProvider::Google),
            Provider::Microsoft => Some(OAuthProvider::Microsoft),
            _ => None,
        }
    }

    pub fn allows_app_password(self) -> bool {
        matches!(self, Provider::Google)
    }

    pub fn requires_bridge(self) -> bool {
        matches!(self, Provider::Proton)
    }

    pub fn default_imap(self) -> (&'static str, u16, Security) {
        match self {
            Provider::Google => ("imap.gmail.com", 993, Security::Tls),
            Provider::Microsoft => ("outlook.office365.com", 993, Security::Tls),
            Provider::Proton => ("127.0.0.1", 1143, Security::StartTls),
            Provider::ICloud => ("imap.mail.me.com", 993, Security::Tls),
            Provider::Yahoo => ("imap.mail.yahoo.com", 993, Security::Tls),
            Provider::Fastmail => ("imap.fastmail.com", 993, Security::Tls),
            Provider::Custom => ("", 993, Security::Tls),
        }
    }

    pub fn default_smtp(self, email: &str) -> (&'static str, u16, Security) {
        match self {
            Provider::Google => ("smtp.gmail.com", 465, Security::Tls),
            Provider::Microsoft => {
                let lower = email.trim().to_ascii_lowercase();
                let personal = ["@outlook.", "@hotmail.", "@live.", "@msn."]
                    .iter()
                    .any(|suffix| lower.contains(suffix));
                if personal {
                    ("smtp-mail.outlook.com", 587, Security::StartTls)
                } else {
                    ("smtp.office365.com", 587, Security::StartTls)
                }
            }
            Provider::Proton => ("127.0.0.1", 1025, Security::StartTls),
            Provider::ICloud => ("smtp.mail.me.com", 587, Security::StartTls),
            Provider::Yahoo => ("smtp.mail.yahoo.com", 465, Security::Tls),
            Provider::Fastmail => ("smtp.fastmail.com", 465, Security::Tls),
            Provider::Custom => ("", 587, Security::StartTls),
        }
    }
}

// ---------------------------------------------------------------------------
// Accounts and secrets (stored only inside the encrypted vault)
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuthMethod {
    Password {
        password: String,
    },
    OAuth {
        provider: OAuthProvider,
        refresh_token: Option<String>,
        access_token: Option<String>,
        expires_at: i64,
    },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub email: String,
    pub provider: Provider,
    pub imap_host: String,
    pub imap_port: u16,
    pub imap_security: Security,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_security: Security,
    pub username: String,
    pub auth: AuthMethod,
    #[serde(default)]
    pub accept_invalid_certs: bool,
    /// In-memory only. Marks a sample account seeded by demo mode
    /// (`MAILDESK_DEMO=1`). It never connects to a real server and is
    /// never written to the vault.
    #[serde(default)]
    pub demo: bool,
}

impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account")
            .field("id", &self.id)
            .field("email", &self.email)
            .field("provider", &self.provider)
            .finish_non_exhaustive()
    }
}

impl Account {
    pub fn from_password(
        name: &str,
        email: &str,
        provider: Provider,
        password: String,
        imap_host: &str,
        imap_port: u16,
        imap_security: Security,
        smtp_host: &str,
        smtp_port: u16,
        smtp_security: Security,
        username: &str,
        accept_invalid_certs: bool,
    ) -> Self {
        let email = email.trim().to_string();
        let username = if username.trim().is_empty() {
            email.clone()
        } else {
            username.trim().to_string()
        };
        let name = if name.trim().is_empty() {
            default_display_name(&email)
        } else {
            name.trim().to_string()
        };
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            email,
            provider,
            imap_host: imap_host.trim().to_string(),
            imap_port,
            imap_security,
            smtp_host: smtp_host.trim().to_string(),
            smtp_port,
            smtp_security,
            username,
            auth: AuthMethod::Password { password },
            accept_invalid_certs,
            demo: false,
        }
    }

    pub fn from_oauth(
        provider: Provider,
        email: &str,
        name: &str,
        oauth_provider: OAuthProvider,
        access_token: String,
        refresh_token: String,
        expires_at: i64,
    ) -> Self {
        let email = email.trim().to_string();
        let (imap_host, imap_port, imap_security) = provider.default_imap();
        let (smtp_host, smtp_port, smtp_security) = provider.default_smtp(&email);
        let name = if name.trim().is_empty() {
            default_display_name(&email)
        } else {
            name.trim().to_string()
        };
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            email: email.clone(),
            provider,
            imap_host: imap_host.to_string(),
            imap_port,
            imap_security,
            smtp_host: smtp_host.to_string(),
            smtp_port,
            smtp_security,
            username: email.clone(),
            auth: AuthMethod::OAuth {
                provider: oauth_provider,
                refresh_token: Some(refresh_token),
                access_token: Some(access_token),
                expires_at,
            },
            accept_invalid_certs: false,
            demo: false,
        }
    }

    pub fn is_oauth(&self) -> bool {
        matches!(self.auth, AuthMethod::OAuth { .. })
    }
}

pub fn default_display_name(email: &str) -> String {
    let local = email.split('@').next().unwrap_or(email);
    let cleaned: String = local
        .split(['.', '_', '-'])
        .filter(|p| !p.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        email.to_string()
    } else {
        cleaned
    }
}

// ---------------------------------------------------------------------------
// Folders, views and messages
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FolderKind {
    Inbox,
    Sent,
    Drafts,
    Archive,
    Spam,
    Trash,
    Other,
}

impl FolderKind {
    pub const UNIFIED: [FolderKind; 6] = [
        FolderKind::Inbox,
        FolderKind::Sent,
        FolderKind::Drafts,
        FolderKind::Archive,
        FolderKind::Spam,
        FolderKind::Trash,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FolderKind::Inbox => "Inbox",
            FolderKind::Sent => "Sent",
            FolderKind::Drafts => "Drafts",
            FolderKind::Archive => "Archive",
            FolderKind::Spam => "Spam",
            FolderKind::Trash => "Trash",
            FolderKind::Other => "Folder",
        }
    }

    pub fn unified_label(self) -> &'static str {
        match self {
            FolderKind::Inbox => "All Inboxes",
            FolderKind::Sent => "Sent",
            FolderKind::Drafts => "Drafts",
            FolderKind::Archive => "Archive",
            FolderKind::Spam => "Spam",
            FolderKind::Trash => "Trash",
            FolderKind::Other => "Folder",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub display_name: String,
    pub kind: FolderKind,
    pub unread: u32,
    pub total: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Unified(FolderKind),
    Starred(Option<String>),
    Folder { account_id: String, folder: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MsgKey {
    pub account_id: String,
    pub folder: String,
    pub uid: u32,
}

#[derive(Clone, Debug)]
pub struct MessageSummary {
    pub key: MsgKey,
    pub folder_kind: FolderKind,
    pub subject: String,
    pub from_name: String,
    pub from_email: String,
    pub to: String,
    pub date_ts: i64,
    pub seen: bool,
    pub flagged: bool,
    pub answered: bool,
    pub size: u32,
    pub message_id: String,
}

impl MessageSummary {
    pub fn sender_label(&self) -> String {
        if self.from_name.trim().is_empty() {
            self.from_email.clone()
        } else {
            self.from_name.clone()
        }
    }

    pub fn participant_label(&self) -> String {
        if matches!(self.folder_kind, FolderKind::Sent | FolderKind::Drafts)
            && !self.to.trim().is_empty()
        {
            format!("To: {}", self.to)
        } else {
            self.sender_label()
        }
    }
}

#[derive(Clone, Debug)]
pub struct MailAttachment {
    pub name: String,
    pub mime: String,
    pub size: usize,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct MessageBody {
    pub key: MsgKey,
    pub subject: String,
    pub from_name: String,
    pub from_email: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub date_ts: i64,
    pub text: String,
    pub links: Vec<String>,
    pub remote_content_blocked: bool,
    pub attachments: Vec<MailAttachment>,
    pub message_id: Option<String>,
    pub references: Vec<String>,
    pub html_only: bool,
}

impl MessageBody {
    pub fn references_header(&self) -> Option<String> {
        let mut ids = self.references.clone();
        if let Some(id) = &self.message_id {
            if !ids.iter().any(|existing| existing == id) {
                ids.push(id.clone());
            }
        }
        if ids.is_empty() {
            None
        } else {
            Some(ids.join(" "))
        }
    }

    pub fn in_reply_to_header(&self) -> Option<String> {
        self.message_id.clone()
    }
}

#[derive(Clone, Debug)]
pub struct OutgoingMail {
    pub account_id: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<PathBuf>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SendOutcome {
    pub saved_to_sent: bool,
    pub warning: Option<String>,
}

// ---------------------------------------------------------------------------
// Folder classification
// ---------------------------------------------------------------------------

pub fn leaf_name(name: &str, delimiter: Option<&str>) -> String {
    let mut leaf = name;
    if let Some(delim) = delimiter {
        if let Some(pos) = name.rfind(delim) {
            leaf = &name[pos + delim.len()..];
        }
    }
    if let Some(pos) = leaf.rfind('/') {
        leaf = &leaf[pos + 1..];
    }
    leaf.trim().to_string()
}

pub fn classify_folder(
    attributes: &[String],
    name: &str,
    delimiter: Option<&str>,
    provider: Provider,
) -> FolderKind {
    let attrs: Vec<String> = attributes.iter().map(|a| a.to_ascii_lowercase()).collect();
    let has = |flag: &str| attrs.iter().any(|a| a == flag);

    if has("\\inbox") {
        return FolderKind::Inbox;
    }
    if has("\\sent") || has("\\sentmail") || has("\\sentitems") {
        return FolderKind::Sent;
    }
    if has("\\drafts") {
        return FolderKind::Drafts;
    }
    if has("\\junk") || has("\\spam") {
        return FolderKind::Spam;
    }
    if has("\\trash") {
        return FolderKind::Trash;
    }
    if has("\\archive") {
        return FolderKind::Archive;
    }
    if has("\\all") {
        return if provider == Provider::Google {
            FolderKind::Archive
        } else {
            FolderKind::Other
        };
    }

    let lower = name.to_ascii_lowercase();
    if lower == "inbox" {
        return FolderKind::Inbox;
    }
    let leaf = leaf_name(name, delimiter).to_ascii_lowercase();
    match leaf.as_str() {
        "sent" | "sent mail" | "sent items" | "sent messages" | "sent-mail" => FolderKind::Sent,
        "drafts" | "draft" => FolderKind::Drafts,
        "spam" | "junk" | "junk e-mail" | "junk email" | "bulk mail" | "bulk" => FolderKind::Spam,
        "trash" | "deleted items" | "deleted messages" | "deleted" | "bin" => FolderKind::Trash,
        "archive" | "archives" => FolderKind::Archive,
        "all mail" if provider == Provider::Google => FolderKind::Archive,
        _ => {
            if lower.ends_with("/spam") || lower.ends_with("/junk") {
                FolderKind::Spam
            } else if lower.ends_with("/trash") || lower.ends_with("/deleted items") {
                FolderKind::Trash
            } else if lower.ends_with("/drafts") {
                FolderKind::Drafts
            } else if lower.ends_with("/sent") || lower.ends_with("/sent mail") {
                FolderKind::Sent
            } else {
                FolderKind::Other
            }
        }
    }
}

pub fn folder_display_name(name: &str, kind: FolderKind, delimiter: Option<&str>) -> String {
    match kind {
        FolderKind::Inbox => "Inbox".to_string(),
        FolderKind::Sent => "Sent".to_string(),
        FolderKind::Drafts => "Drafts".to_string(),
        FolderKind::Archive => {
            if name.to_ascii_lowercase().contains("all mail") {
                "All Mail".to_string()
            } else {
                "Archive".to_string()
            }
        }
        FolderKind::Spam => "Spam".to_string(),
        FolderKind::Trash => "Trash".to_string(),
        FolderKind::Other => {
            let leaf = leaf_name(name, delimiter);
            if leaf.is_empty() {
                name.to_string()
            } else {
                leaf
            }
        }
    }
}

pub fn sort_folders(folders: &mut [Folder]) {
    fn rank(kind: FolderKind) -> u8 {
        match kind {
            FolderKind::Inbox => 0,
            FolderKind::Sent => 1,
            FolderKind::Drafts => 2,
            FolderKind::Archive => 3,
            FolderKind::Spam => 4,
            FolderKind::Trash => 5,
            FolderKind::Other => 6,
        }
    }
    folders.sort_by(|a, b| {
        rank(a.kind)
            .cmp(&rank(b.kind))
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
}

/// Find a folder for a special purpose. `folder_id` is the raw IMAP mailbox name.
pub fn find_special_folder(folders: &[Folder], kind: FolderKind) -> Option<&Folder> {
    folders.iter().find(|f| f.kind == kind)
}

/// Basic email address check for compose validation. Full validation happens on
/// the server; this catches obvious typos before sending.
pub fn looks_like_email(value: &str) -> bool {
    let value = extract_email(value);
    let value = value.trim();
    if value.is_empty() || value.contains(char::is_whitespace) {
        return false;
    }
    let mut parts = value.split('@');
    let local = parts.next().unwrap_or("");
    let domain = parts.next().unwrap_or("");
    parts.next().is_none()
        && !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

/// Split a comma or semicolon separated address list.
pub fn split_addresses(input: &str) -> Vec<String> {
    input
        .split([',', ';'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Extract bare addresses from a header list like `A <a@b.com>, c@d.com`.
pub fn extract_email(address: &str) -> String {
    let address = address.trim();
    if let (Some(start), Some(end)) = (address.rfind('<'), address.rfind('>')) {
        if start < end {
            return address[start + 1..end].trim().to_string();
        }
    }
    address.to_string()
}

/// Group cached summaries by message id for views that merge folders.
pub fn dedupe_summaries(messages: Vec<MessageSummary>) -> Vec<MessageSummary> {
    let mut seen: HashMap<(String, String), usize> = HashMap::new();
    let mut out: Vec<MessageSummary> = Vec::with_capacity(messages.len());
    for message in messages {
        let id_key = if message.message_id.is_empty() {
            format!(
                "{}|{}|{}|{}",
                message.account_id_for_dedupe(),
                message.from_email,
                message.subject,
                message.date_ts
            )
        } else {
            message.message_id.clone()
        };
        let key = (message.key.account_id.clone(), id_key);
        match seen.get(&key) {
            Some(&index) => {
                // Prefer the Inbox copy over the All Mail copy, otherwise keep the first.
                if message.folder_kind == FolderKind::Inbox
                    && out[index].folder_kind != FolderKind::Inbox
                {
                    out[index] = message;
                }
            }
            None => {
                seen.insert(key, out.len());
                out.push(message);
            }
        }
    }
    out
}

impl MessageSummary {
    fn account_id_for_dedupe(&self) -> &str {
        &self.key.account_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_folders() {
        assert_eq!(classify_folder(&[], "INBOX", Some("/"), Provider::Custom), FolderKind::Inbox);
        assert_eq!(
            classify_folder(&["\\sent".into()], "[Gmail]/Sent Mail", Some("/"), Provider::Google),
            FolderKind::Sent
        );
        assert_eq!(
            classify_folder(&["\\junk".into()], "[Gmail]/Spam", Some("/"), Provider::Google),
            FolderKind::Spam
        );
        assert_eq!(
            classify_folder(&[], "[Gmail]/All Mail", Some("/"), Provider::Google),
            FolderKind::Archive
        );
        assert_eq!(
            classify_folder(&[], "Deleted Items", Some("/"), Provider::Custom),
            FolderKind::Trash
        );
        assert_eq!(
            classify_folder(&[], "Receipts/2026", Some("/"), Provider::Custom),
            FolderKind::Other
        );
        assert_eq!(classify_folder(&["\\drafts".into()], "Entwürfe", Some("/"), Provider::Custom), FolderKind::Drafts);
    }

    #[test]
    fn display_names_are_friendly() {
        assert_eq!(folder_display_name("INBOX", FolderKind::Inbox, Some("/")), "Inbox");
        assert_eq!(
            folder_display_name("[Gmail]/All Mail", FolderKind::Archive, Some("/")),
            "All Mail"
        );
        assert_eq!(
            folder_display_name("[Gmail]/Receipts", FolderKind::Other, Some("/")),
            "Receipts"
        );
    }

    #[test]
    fn validates_basic_email_addresses() {
        assert!(looks_like_email("person@example.com"));
        assert!(looks_like_email("Person <person@example.com>"));
        assert!(!looks_like_email("person@example"));
        assert!(!looks_like_email("not an email"));
        assert!(!looks_like_email("a@b@c.com"));
        assert_eq!(extract_email("Person <person@example.com>"), "person@example.com");
        assert_eq!(
            split_addresses("a@b.com, c@d.com; e@f.com"),
            vec!["a@b.com", "c@d.com", "e@f.com"]
        );
    }

    #[test]
    fn microsoft_smtp_matches_account_type() {
        assert_eq!(
            Provider::Microsoft.default_smtp("me@outlook.com").0,
            "smtp-mail.outlook.com"
        );
        assert_eq!(
            Provider::Microsoft.default_smtp("me@contoso.com").0,
            "smtp.office365.com"
        );
    }

    #[test]
    fn provider_defaults_for_proton_use_local_bridge() {
        assert_eq!(Provider::Proton.default_imap(), ("127.0.0.1", 1143, Security::StartTls));
        assert_eq!(Provider::Proton.default_smtp("x@proton.me"), ("127.0.0.1", 1025, Security::StartTls));
    }
}
