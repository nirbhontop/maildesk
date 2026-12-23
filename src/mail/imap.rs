use crate::model::{Account, Security};
use imap::types::{Fetch, Flag, NameAttribute, StatusAttribute, UnsolicitedResponse};
use imap::Session;
use native_tls::{TlsConnector, TlsStream};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct RawFolder {
    pub name: String,
    pub attributes: Vec<String>,
    pub delimiter: Option<String>,
    pub selectable: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FetchedMessage {
    pub uid: Option<u32>,
    pub flags: Vec<String>,
    pub internal_date_ts: Option<i64>,
    pub size: Option<u32>,
    pub header: Option<Vec<u8>>,
    pub body: Option<Vec<u8>>,
}

impl FetchedMessage {
    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f.eq_ignore_ascii_case(flag))
    }
}

pub enum ImapSession {
    Tls(Session<TlsStream<TcpStream>>),
    Plain(Session<TcpStream>),
}

fn tls_domain(host: &str) -> String {
    if host == "127.0.0.1" || host == "::1" || host.eq_ignore_ascii_case("localhost") {
        "localhost".to_string()
    } else {
        host.to_string()
    }
}

fn tcp_connect(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Could not look up {host}: {e}"))?;
    let mut last_error = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(e) => last_error = Some(e),
        }
    }
    Err(format!(
        "Could not connect to {host}:{port}: {}",
        last_error
            .map(|e| e.to_string())
            .unwrap_or_else(|| "no address was found".to_string())
    ))
}

fn build_tls_connector(accept_invalid_certs: bool) -> Result<TlsConnector, String> {
    let mut builder = TlsConnector::builder();
    if accept_invalid_certs {
        builder.danger_accept_invalid_certs(true);
        builder.danger_accept_invalid_hostnames(true);
    }
    builder
        .build()
        .map_err(|e| format!("Could not set up TLS: {e}"))
}

fn friendly_login_error(error: &imap::Error, oauth: bool, provider: crate::model::Provider) -> String {
    let detail = error.to_string();
    let lower = detail.to_ascii_lowercase();
    let is_auth_failure = lower.contains("auth") || lower.contains("login") || lower.contains("credentials");
    let hint = if provider == crate::model::Provider::Google && !oauth && is_auth_failure {
        " Gmail requires an App Password or Sign in with Google. A normal Gmail password does not work over IMAP. Enable 2-Step Verification in your Google Account, then create an app password for Mail."
    } else if provider == crate::model::Provider::Microsoft
        && !oauth
        && is_auth_failure
    {
        " Microsoft accounts need Sign in with Microsoft (OAuth)."
    } else if provider == crate::model::Provider::Proton {
        " Check that Proton Mail Bridge is running and use the Bridge password from Mailbox details."
    } else if oauth {
        " The sign-in token may have expired. Try again, or remove and re-add the account."
    } else if is_auth_failure {
        " Check your username and app password."
    } else {
        ""
    };
    let short = if detail.chars().count() > 240 {
        let mut cut: String = detail.chars().take(240).collect();
        cut.push('…');
        cut
    } else {
        detail
    };
    if oauth {
        format!("IMAP sign-in was refused: {short}.{hint}")
    } else {
        format!("IMAP sign-in was refused: {short}.{hint}")
    }
}

fn authenticate<T: Read + Write>(
    client: imap::Client<T>,
    username: &str,
    secret: &str,
    oauth: bool,
    provider: crate::model::Provider,
) -> Result<Session<T>, String> {
    if oauth {
        struct XOAuth2<'a> {
            username: &'a str,
            access_token: &'a str,
        }
        impl imap::Authenticator for XOAuth2<'_> {
            type Response = String;
            fn process(&self, _challenge: &[u8]) -> Self::Response {
                format!(
                    "user={}\x01auth=Bearer {}\x01\x01",
                    self.username, self.access_token
                )
            }
        }
        let auth = XOAuth2 {
            username,
            access_token: secret,
        };
        client
            .authenticate("XOAUTH2", &auth)
            .map_err(|(e, _)| friendly_login_error(&e, true, provider))
    } else {
        client
            .login(username, secret)
            .map_err(|(e, _)| friendly_login_error(&e, false, provider))
    }
}

pub fn connect(account: &Account, secret: &str, oauth: bool) -> Result<ImapSession, String> {
    let host = account.imap_host.trim();
    if host.is_empty() {
        return Err("No IMAP server is set for this account.".to_string());
    }
    let tcp = tcp_connect(host, account.imap_port, Duration::from_secs(15))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(30)));
    let tls = build_tls_connector(account.accept_invalid_certs)?;
    let domain = tls_domain(host);

    match account.imap_security {
        Security::Tls => {
            let stream = tls
                .connect(&domain, tcp)
                .map_err(|e| format!("TLS handshake with {host} failed: {e}"))?;
            let mut client = imap::Client::new(stream);
            client
                .read_greeting()
                .map_err(|e| format!("The IMAP server at {host} did not greet us: {e}"))?;
            let session = authenticate(client, &account.username, secret, oauth, account.provider)?;
            Ok(ImapSession::Tls(session))
        }
        Security::StartTls => {
            let mut client = imap::Client::new(tcp);
            client
                .read_greeting()
                .map_err(|e| format!("The IMAP server at {host} did not greet us: {e}"))?;
            let client = client
                .secure(&domain, &tls)
                .map_err(|e| format!("STARTTLS with {host} failed: {e}"))?;
            let session = authenticate(client, &account.username, secret, oauth, account.provider)?;
            Ok(ImapSession::Tls(session))
        }
        Security::None => {
            let mut client = imap::Client::new(tcp);
            client
                .read_greeting()
                .map_err(|e| format!("The IMAP server at {host} did not greet us: {e}"))?;
            let session = authenticate(client, &account.username, secret, oauth, account.provider)?;
            Ok(ImapSession::Plain(session))
        }
    }
}

fn own_fetches(fetches: &[Fetch]) -> Vec<FetchedMessage> {
    fetches
        .iter()
        .map(|f| FetchedMessage {
            uid: f.uid,
            flags: f.flags().iter().map(|flag| flag.to_string()).collect(),
            internal_date_ts: f.internal_date().map(|d| d.timestamp()),
            size: f.size,
            header: f.header().map(|bytes| bytes.to_vec()),
            body: f.body().map(|bytes| bytes.to_vec()),
        })
        .collect()
}

fn own_folders(names: &[imap::types::Name]) -> Vec<RawFolder> {
    names
        .iter()
        .map(|name| {
            let attributes: Vec<String> = name
                .attributes()
                .iter()
                .map(|attr| match attr {
                    NameAttribute::NoInferiors => "\\Noinferiors".to_string(),
                    NameAttribute::NoSelect => "\\Noselect".to_string(),
                    NameAttribute::Marked => "\\Marked".to_string(),
                    NameAttribute::Unmarked => "\\Unmarked".to_string(),
                    NameAttribute::Custom(value) => value.to_string(),
                })
                .collect();
            let selectable = !attributes.iter().any(|a| {
                a.eq_ignore_ascii_case("\\Noselect") || a.eq_ignore_ascii_case("\\NonExistent")
            });
            RawFolder {
                name: name.name().to_string(),
                attributes,
                delimiter: name.delimiter().map(ToString::to_string),
                selectable,
            }
        })
        .collect()
}

fn status_counts_impl<T: Read + Write>(
    session: &mut Session<T>,
    folder: &str,
) -> Result<Option<(u32, u32)>, imap::Error> {
    while session.unsolicited_responses.try_recv().is_ok() {}
    let _ = session.status(folder, "(MESSAGES UNSEEN)")?;
    let mut messages = None;
    let mut unseen = None;
    while let Ok(response) = session.unsolicited_responses.try_recv() {
        if let UnsolicitedResponse::Status {
            mailbox,
            attributes,
        } = response
        {
            if mailbox.eq_ignore_ascii_case(folder) {
                for attr in attributes {
                    match attr {
                        StatusAttribute::Messages(n) => messages = Some(n),
                        StatusAttribute::Unseen(n) => unseen = Some(n),
                        _ => {}
                    }
                }
                break;
            }
        }
    }
    Ok(match (messages, unseen) {
        (Some(total), Some(unread)) => Some((unread, total)),
        (Some(total), None) => Some((0, total)),
        _ => None,
    })
}

impl ImapSession {
    pub fn supports(&mut self, feature: &str) -> bool {
        let result = match self {
            ImapSession::Tls(s) => s.capabilities(),
            ImapSession::Plain(s) => s.capabilities(),
        };
        result.map(|caps| caps.has_str(feature)).unwrap_or(false)
    }

    pub fn list_folders(&mut self) -> Result<Vec<RawFolder>, String> {
        let result = match self {
            ImapSession::Tls(s) => s.list(Some(""), Some("*")),
            ImapSession::Plain(s) => s.list(Some(""), Some("*")),
        };
        let names = result.map_err(|e| format!("Could not list folders: {e}"))?;
        Ok(own_folders(&names))
    }

    pub fn select(&mut self, folder: &str) -> Result<(), String> {
        let result = match self {
            ImapSession::Tls(s) => s.select(folder),
            ImapSession::Plain(s) => s.select(folder),
        };
        result
            .map(|_| ())
            .map_err(|e| format!("Could not open the folder “{folder}”: {e}"))
    }

    pub fn uid_search(&mut self, query: &str) -> Result<Vec<u32>, String> {
        let result = match self {
            ImapSession::Tls(s) => s.uid_search(query),
            ImapSession::Plain(s) => s.uid_search(query),
        };
        let mut ids: Vec<u32> = result
            .map_err(|e| format!("Could not search the folder: {e}"))?
            .into_iter()
            .collect();
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn uid_fetch(&mut self, uid_set: &str, query: &str) -> Result<Vec<FetchedMessage>, String> {
        let result = match self {
            ImapSession::Tls(s) => s.uid_fetch(uid_set, query),
            ImapSession::Plain(s) => s.uid_fetch(uid_set, query),
        };
        let fetches = result.map_err(|e| format!("Could not load messages: {e}"))?;
        Ok(own_fetches(&fetches))
    }

    pub fn uid_store(&mut self, uid: u32, query: &str) -> Result<(), String> {
        let result = match self {
            ImapSession::Tls(s) => s.uid_store(uid.to_string(), query),
            ImapSession::Plain(s) => s.uid_store(uid.to_string(), query),
        };
        result
            .map(|_| ())
            .map_err(|e| format!("Could not change the message: {e}"))
    }

    pub fn uid_copy(&mut self, uid: u32, target: &str) -> Result<(), String> {
        let result = match self {
            ImapSession::Tls(s) => s.uid_copy(uid.to_string(), target),
            ImapSession::Plain(s) => s.uid_copy(uid.to_string(), target),
        };
        result.map_err(|e| format!("Could not copy the message: {e}"))
    }

    pub fn uid_mv(&mut self, uid: u32, target: &str) -> Result<(), String> {
        let result = match self {
            ImapSession::Tls(s) => s.uid_mv(uid.to_string(), target),
            ImapSession::Plain(s) => s.uid_mv(uid.to_string(), target),
        };
        result.map_err(|e| format!("Could not move the message: {e}"))
    }

    pub fn expunge(&mut self) -> Result<(), String> {
        let result = match self {
            ImapSession::Tls(s) => s.expunge(),
            ImapSession::Plain(s) => s.expunge(),
        };
        result.map(|_| ()).map_err(|e| format!("Could not finish deleting: {e}"))
    }

    pub fn uid_expunge(&mut self, uid: u32) -> Result<(), String> {
        let result = match self {
            ImapSession::Tls(s) => s.uid_expunge(uid.to_string()),
            ImapSession::Plain(s) => s.uid_expunge(uid.to_string()),
        };
        result
            .map(|_| ())
            .map_err(|e| format!("Could not finish deleting: {e}"))
    }

    pub fn create_folder(&mut self, folder: &str) -> Result<(), String> {
        let result = match self {
            ImapSession::Tls(s) => s.create(folder),
            ImapSession::Plain(s) => s.create(folder),
        };
        result
            .map(|_| ())
            .map_err(|e| format!("Could not create the folder “{folder}”: {e}"))
    }

    pub fn append(&mut self, folder: &str, data: &[u8], draft: bool) -> Result<(), String> {
        let flags: Vec<Flag<'static>> = if draft {
            vec![Flag::Draft, Flag::Seen]
        } else {
            vec![Flag::Seen]
        };
        let result = match self {
            ImapSession::Tls(s) => s.append_with_flags(folder, data, &flags),
            ImapSession::Plain(s) => s.append_with_flags(folder, data, &flags),
        };
        result.map_err(|e| format!("Could not save to “{folder}”: {e}"))
    }

    pub fn status_counts(&mut self, folder: &str) -> Result<Option<(u32, u32)>, String> {
        let result = match self {
            ImapSession::Tls(s) => status_counts_impl(s, folder),
            ImapSession::Plain(s) => status_counts_impl(s, folder),
        };
        result.map_err(|e| format!("Could not read folder status: {e}"))
    }

    pub fn logout(self) {
        match self {
            ImapSession::Tls(mut s) => {
                let _ = s.logout();
            }
            ImapSession::Plain(mut s) => {
                let _ = s.logout();
            }
        }
    }
}
