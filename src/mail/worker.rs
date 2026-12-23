use crate::mail::imap::{self, ImapSession};
use crate::mail::smtp;
use crate::mime;
use crate::model::{
    classify_folder, find_special_folder, folder_display_name, sort_folders, Account, AuthMethod,
    Folder, FolderKind, MessageBody, MessageSummary, MsgKey, OAuthProvider, OutgoingMail,
    SendOutcome,
};
use crate::oauth;
use crate::vault::Vault;
use chrono::Utc;
use eframe::egui::Context;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

const PAGE_SIZE: usize = 40;
const HEADER_QUERY: &str = "(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER])";

#[derive(Clone, Copy, Debug)]
pub enum MoveKind {
    Trash,
    Spam,
    Inbox,
    Archive,
}

pub enum WorkerCommand {
    RefreshAll,
    LoadFolder { folder: String, reset: bool },
    LoadBody { key: MsgKey },
    MarkSeen { key: MsgKey, seen: bool },
    MarkFlagged { key: MsgKey, flagged: bool },
    MoveToKind { key: MsgKey, kind: MoveKind },
    MoveToFolder { key: MsgKey, folder: String },
    DeleteForever { key: MsgKey },
    Send { mail: OutgoingMail },
    SaveDraft { mail: OutgoingMail },
}

pub enum WorkerEvent {
    Folders {
        account_id: String,
        folders: Vec<Folder>,
        refresh: bool,
    },
    FolderStatus {
        account_id: String,
        folder: String,
        unread: u32,
        total: u32,
    },
    FolderError {
        account_id: String,
        folder: Option<String>,
        message: String,
    },
    Messages {
        account_id: String,
        folder: String,
        messages: Vec<MessageSummary>,
        reset: bool,
        has_more: bool,
        total: u32,
    },
    Body {
        key: MsgKey,
        result: Result<MessageBody, String>,
    },
    FlagChanged {
        key: MsgKey,
        seen: Option<bool>,
        flagged: Option<bool>,
    },
    MessageMoved {
        key: MsgKey,
        target_folder: String,
        target_kind: FolderKind,
    },
    MessageDeleted {
        key: MsgKey,
    },
    OperationError {
        account_id: String,
        message: String,
    },
    SendFinished {
        account_id: String,
        result: Result<SendOutcome, String>,
    },
    DraftFinished {
        account_id: String,
        result: Result<(), String>,
    },
    TokenUpdated {
        account_id: String,
        access_token: String,
        refresh_token: Option<String>,
        expires_at: i64,
    },
}

#[derive(Clone)]
pub struct WorkerHandle {
    tx: Sender<WorkerCommand>,
}

impl WorkerHandle {
    pub fn send(&self, command: WorkerCommand) {
        let _ = self.tx.send(command);
    }
}

pub fn spawn(
    account: Account,
    vault: Arc<Mutex<Option<Vault>>>,
    event_tx: Sender<WorkerEvent>,
    ctx: Context,
) -> Result<WorkerHandle, String> {
    let (tx, rx) = mpsc::channel();
    let name = format!("maildesk-{}", account.email);
    thread::Builder::new()
        .name(name)
        .spawn(move || {
            let worker = Worker {
                account,
                vault,
                event_tx,
                ctx,
                session: None,
                selected: None,
                folders: Vec::new(),
                uids: HashMap::new(),
                loaded: HashMap::new(),
                supports_move: false,
                supports_uidplus: false,
            };
            worker.run(rx);
        })
        .map_err(|e| format!("Could not start the mail worker: {e}"))?;
    Ok(WorkerHandle { tx })
}

struct Worker {
    account: Account,
    vault: Arc<Mutex<Option<Vault>>>,
    event_tx: Sender<WorkerEvent>,
    ctx: Context,
    session: Option<ImapSession>,
    selected: Option<String>,
    folders: Vec<Folder>,
    uids: HashMap<String, Vec<u32>>,
    loaded: HashMap<String, usize>,
    supports_move: bool,
    supports_uidplus: bool,
}

impl Worker {
    fn emit(&self, event: WorkerEvent) {
        let _ = self.event_tx.send(event);
        self.ctx.request_repaint();
    }

    fn operation_error(&self, message: impl Into<String>) {
        self.emit(WorkerEvent::OperationError {
            account_id: self.account.id.clone(),
            message: message.into(),
        });
    }

    fn folder_error(&self, folder: Option<&str>, message: impl Into<String>) {
        self.emit(WorkerEvent::FolderError {
            account_id: self.account.id.clone(),
            folder: folder.map(ToString::to_string),
            message: message.into(),
        });
    }

    fn run(mut self, rx: Receiver<WorkerCommand>) {
        while let Ok(command) = rx.recv() {
            match command {
                WorkerCommand::RefreshAll => self.refresh_all(),
                WorkerCommand::LoadFolder { folder, reset } => self.load_folder(&folder, reset),
                WorkerCommand::LoadBody { key } => self.load_body(&key),
                WorkerCommand::MarkSeen { key, seen } => self.mark_seen(&key, seen),
                WorkerCommand::MarkFlagged { key, flagged } => self.mark_flagged(&key, flagged),
                WorkerCommand::MoveToKind { key, kind } => self.move_to_kind(&key, kind),
                WorkerCommand::MoveToFolder { key, folder } => self.move_to_folder(&key, &folder),
                WorkerCommand::DeleteForever { key } => self.delete_forever(&key),
                WorkerCommand::Send { mail } => self.handle_send(&mail),
                WorkerCommand::SaveDraft { mail } => self.handle_draft(&mail),
            }
        }
        if let Some(session) = self.session.take() {
            session.logout();
        }
    }

    fn disconnect(&mut self) {
        if let Some(session) = self.session.take() {
            session.logout();
        }
        self.selected = None;
        self.supports_move = false;
        self.supports_uidplus = false;
    }

    // -----------------------------------------------------------------------
    // Credentials, token refresh and connection
    // -----------------------------------------------------------------------

    fn oauth_provider_label(provider: OAuthProvider) -> &'static str {
        match provider {
            OAuthProvider::Google => "Google",
            OAuthProvider::Microsoft => "Microsoft",
        }
    }

    fn credential(&mut self) -> Result<(String, bool), String> {
        let needs_refresh = match &self.account.auth {
            AuthMethod::Password { password } => return Ok((password.clone(), false)),
            AuthMethod::OAuth {
                access_token,
                expires_at,
                ..
            } => {
                let now = Utc::now().timestamp();
                match access_token {
                    Some(token) if !token.is_empty() && *expires_at > now + 90 => {
                        return Ok((token.clone(), true));
                    }
                    _ => true,
                }
            }
        };
        if !needs_refresh {
            unreachable!();
        }

        let (provider, refresh_token) = match &self.account.auth {
            AuthMethod::OAuth {
                provider,
                refresh_token,
                ..
            } => (*provider, refresh_token.clone()),
            _ => return Err("This account has no saved sign-in.".to_string()),
        };
        let refresh_token = refresh_token.ok_or_else(|| {
            format!(
                "The {} sign-in has expired and no refresh token is saved. Remove the account and add it again.",
                Self::oauth_provider_label(provider)
            )
        })?;
        let client = {
            let guard = self
                .vault
                .lock()
                .map_err(|_| "The local vault is locked.".to_string())?;
            let vault = guard
                .as_ref()
                .ok_or_else(|| "The local vault is locked.".to_string())?;
            vault.data().oauth.get(provider).clone()
        };
        if client.client_id.trim().is_empty() {
            return Err(format!(
                "The {} OAuth client ID is missing. Remove and re-add the account to enter it again.",
                Self::oauth_provider_label(provider)
            ));
        }
        let refreshed = oauth::refresh_access_token(provider, &client, &refresh_token).map_err(|e| {
            format!(
                "Could not renew the {} sign-in: {e}. Remove and re-add the account if this continues.",
                Self::oauth_provider_label(provider)
            )
        })?;
        if let AuthMethod::OAuth {
            access_token,
            refresh_token: stored_refresh,
            expires_at,
            ..
        } = &mut self.account.auth
        {
            *access_token = Some(refreshed.access_token.clone());
            *expires_at = refreshed.expires_at;
            if let Some(new_refresh) = &refreshed.refresh_token {
                *stored_refresh = Some(new_refresh.clone());
            }
        }
        self.emit(WorkerEvent::TokenUpdated {
            account_id: self.account.id.clone(),
            access_token: refreshed.access_token.clone(),
            refresh_token: refreshed.refresh_token.clone(),
            expires_at: refreshed.expires_at,
        });
        Ok((refreshed.access_token, true))
    }

    fn ensure_session(&mut self) -> Result<(), String> {
        if self.session.is_some() {
            return Ok(());
        }
        let (secret, oauth) = self.credential()?;
        let session = imap::connect(&self.account, &secret, oauth)?;
        self.session = Some(session);
        self.selected = None;
        self.supports_move = self
            .session
            .as_mut()
            .map(|s| s.supports("MOVE"))
            .unwrap_or(false);
        self.supports_uidplus = self
            .session
            .as_mut()
            .map(|s| s.supports("UIDPLUS"))
            .unwrap_or(false);
        Ok(())
    }

    fn ensure_selected(&mut self, folder: &str) -> Result<(), String> {
        if self.selected.as_deref() == Some(folder) {
            return Ok(());
        }
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| "Not connected to the mail server.".to_string())?;
        session.select(folder)?;
        self.selected = Some(folder.to_string());
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Folders and counts
    // -----------------------------------------------------------------------

    fn set_folder_counts(&mut self, folder: &str, unread: u32, total: u32) {
        if let Some(entry) = self.folders.iter_mut().find(|f| f.name == folder) {
            entry.unread = unread;
            entry.total = total;
        }
        self.emit(WorkerEvent::FolderStatus {
            account_id: self.account.id.clone(),
            folder: folder.to_string(),
            unread,
            total,
        });
    }

    fn refresh_all(&mut self) {
        if let Err(error) = self.ensure_session() {
            self.folder_error(None, error);
            return;
        }
        let raw_folders = match self.session.as_mut().expect("session exists").list_folders() {
            Ok(folders) => folders,
            Err(error) => {
                self.disconnect();
                self.folder_error(None, error);
                return;
            }
        };

        let mut folders: Vec<Folder> = Vec::new();
        for raw in raw_folders {
            if !raw.selectable {
                continue;
            }
            let name = raw.name.trim().to_string();
            if name.is_empty() || folders.iter().any(|f| f.name == name) {
                continue;
            }
            let kind = classify_folder(
                &raw.attributes,
                &name,
                raw.delimiter.as_deref(),
                self.account.provider,
            );
            let display_name = folder_display_name(&name, kind, raw.delimiter.as_deref());
            folders.push(Folder {
                name,
                display_name,
                kind,
                unread: 0,
                total: 0,
            });
        }
        sort_folders(&mut folders);

        for folder in &mut folders {
            let status = self
                .session
                .as_mut()
                .and_then(|s| s.status_counts(&folder.name).ok())
                .flatten();
            if let Some((unread, total)) = status {
                folder.unread = unread;
                folder.total = total;
            }
        }

        self.folders = folders;
        self.uids.clear();
        self.loaded.clear();
        self.selected = None;
        self.emit(WorkerEvent::Folders {
            account_id: self.account.id.clone(),
            folders: self.folders.clone(),
            refresh: true,
        });
    }

    fn update_selected_folder_counts(&mut self, folder: &str) {
        let counts = {
            let Some(session) = self.session.as_mut() else {
                return;
            };
            let total = session.uid_search("ALL").map(|ids| ids.len() as u32);
            let unread = session.uid_search("UNSEEN").map(|ids| ids.len() as u32);
            match (total, unread) {
                (Ok(total), Ok(unread)) => Some((unread, total)),
                _ => None,
            }
        };
        if let Some((unread, total)) = counts {
            self.set_folder_counts(folder, unread, total);
        }
    }

    fn update_folder_counts_via_status(&mut self, folder: &str) {
        let status = self
            .session
            .as_mut()
            .and_then(|s| s.status_counts(folder).ok())
            .flatten();
        if let Some((unread, total)) = status {
            self.set_folder_counts(folder, unread, total);
        }
    }

    /// Find a folder for a special purpose, creating a sensible folder when
    /// the server has none (Spam, Archive, Drafts).
    fn ensure_special_folder(&mut self, kind: FolderKind) -> Result<Folder, String> {
        if let Some(folder) = find_special_folder(&self.folders, kind) {
            return Ok(folder.clone());
        }
        if kind == FolderKind::Inbox {
            if let Some(folder) = self
                .folders
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case("INBOX"))
            {
                return Ok(folder.clone());
            }
        }
        let candidates: &[&str] = match kind {
            FolderKind::Spam => &["Spam", "Junk", "Junk E-mail"],
            FolderKind::Archive => &["Archive", "Archives"],
            FolderKind::Drafts => &["Drafts", "Draft"],
            _ => &[],
        };
        if candidates.is_empty() {
            return Err(format!(
                "No {} folder was found for {}. Refresh the account and try again.",
                kind.label(),
                self.account.email
            ));
        }
        let mut last_error = String::new();
        for candidate in candidates {
            let created = self
                .session
                .as_mut()
                .ok_or_else(|| "Not connected to the mail server.".to_string())?
                .create_folder(candidate);
            match created {
                Ok(()) => {
                    let folder = Folder {
                        name: (*candidate).to_string(),
                        display_name: folder_display_name(candidate, kind, None),
                        kind,
                        unread: 0,
                        total: 0,
                    };
                    self.folders.push(folder.clone());
                    sort_folders(&mut self.folders);
                    self.emit(WorkerEvent::Folders {
                        account_id: self.account.id.clone(),
                        folders: self.folders.clone(),
                        refresh: false,
                    });
                    return Ok(folder);
                }
                Err(e) => last_error = e,
            }
        }
        Err(format!(
            "Could not create a {} folder: {}",
            kind.label(),
            last_error
        ))
    }

    // -----------------------------------------------------------------------
    // Loading folders and messages
    // -----------------------------------------------------------------------

    fn load_folder(&mut self, folder: &str, reset: bool) {
        let Some(folder_info) = self.folders.iter().find(|f| f.name == folder).cloned() else {
            self.folder_error(Some(folder), "This folder is not in the account folder list. Refresh the account.");
            return;
        };
        if let Err(error) = self.ensure_session() {
            self.folder_error(Some(folder), error);
            return;
        }
        if reset {
            self.uids.remove(folder);
            self.loaded.remove(folder);
        }
        let need_search = !self.uids.contains_key(folder);
        if let Err(error) = self.ensure_selected(folder) {
            self.folder_error(Some(folder), error);
            return;
        }
        if need_search {
            let ids = match self.session.as_mut().expect("session exists").uid_search("ALL") {
                Ok(ids) => ids,
                Err(error) => {
                    self.disconnect();
                    self.folder_error(Some(folder), error);
                    return;
                }
            };
            self.uids.insert(folder.to_string(), ids);
            self.loaded.insert(folder.to_string(), 0);
        }

        let total = self.uids.get(folder).map(|ids| ids.len()).unwrap_or(0);
        let loaded = self.loaded.get(folder).copied().unwrap_or(0);
        if loaded >= total {
            if reset {
                self.emit(WorkerEvent::Messages {
                    account_id: self.account.id.clone(),
                    folder: folder.to_string(),
                    messages: Vec::new(),
                    reset: true,
                    has_more: false,
                    total: total as u32,
                });
            }
            let unread = self
                .session
                .as_mut()
                .and_then(|s| s.uid_search("UNSEEN").ok())
                .map(|ids| ids.len() as u32)
                .unwrap_or(folder_info.unread);
            self.set_folder_counts(folder, unread, total as u32);
            return;
        }

        let end = total - loaded;
        let start = end.saturating_sub(PAGE_SIZE);
        let batch: Vec<u32> = self.uids.get(folder).expect("uids exist")[start..end].to_vec();
        let uid_set = batch
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");

        let fetches = match self
            .session
            .as_mut()
            .expect("session exists")
            .uid_fetch(&uid_set, HEADER_QUERY)
        {
            Ok(fetches) => fetches,
            Err(error) => {
                self.folder_error(Some(folder), error);
                return;
            }
        };
        let mut summaries: Vec<MessageSummary> = fetches
            .iter()
            .filter_map(|fetch| {
                let uid = fetch.uid?;
                let info = mime::parse_header_info(fetch.header.as_deref().unwrap_or(&[]));
                let date_ts = if info.date_ts > 0 {
                    info.date_ts
                } else {
                    fetch.internal_date_ts.unwrap_or(0)
                };
                Some(MessageSummary {
                    key: MsgKey {
                        account_id: self.account.id.clone(),
                        folder: folder.to_string(),
                        uid,
                    },
                    folder_kind: folder_info.kind,
                    subject: info.subject,
                    from_name: info.from_name,
                    from_email: info.from_email,
                    to: info.to,
                    date_ts,
                    seen: fetch.has_flag("\\Seen"),
                    flagged: fetch.has_flag("\\Flagged"),
                    answered: fetch.has_flag("\\Answered"),
                    size: fetch.size.unwrap_or(0),
                    message_id: info.message_id,
                })
            })
            .collect();
        summaries.sort_by(|a, b| b.date_ts.cmp(&a.date_ts).then_with(|| b.key.uid.cmp(&a.key.uid)));

        let new_loaded = loaded + batch.len();
        self.loaded.insert(folder.to_string(), new_loaded);
        let has_more = new_loaded < total;

        let unread = self
            .session
            .as_mut()
            .and_then(|s| s.uid_search("UNSEEN").ok())
            .map(|ids| ids.len() as u32)
            .unwrap_or(folder_info.unread);

        self.emit(WorkerEvent::Messages {
            account_id: self.account.id.clone(),
            folder: folder.to_string(),
            messages: summaries,
            reset,
            has_more,
            total: total as u32,
        });
        self.set_folder_counts(folder, unread, total as u32);
    }

    fn load_body(&mut self, key: &MsgKey) {
        let result = (|| -> Result<MessageBody, String> {
            self.ensure_session()?;
            self.ensure_selected(&key.folder)?;
            let fetches = self
                .session
                .as_mut()
                .ok_or_else(|| "Not connected to the mail server.".to_string())?
                .uid_fetch(&key.uid.to_string(), "(UID FLAGS BODY.PEEK[])")?;
            let raw = fetches
                .iter()
                .find_map(|f| f.body.as_deref())
                .ok_or_else(|| "The mail server returned no content for this message.".to_string())?;
            mime::parse_message(raw, key.clone())
        })();
        self.emit(WorkerEvent::Body {
            key: key.clone(),
            result,
        });
    }

    // -----------------------------------------------------------------------
    // Flags and moving messages
    // -----------------------------------------------------------------------

    fn mark_seen(&mut self, key: &MsgKey, seen: bool) {
        let result = (|| -> Result<(), String> {
            self.ensure_session()?;
            self.ensure_selected(&key.folder)?;
            let query = if seen {
                "+FLAGS.SILENT (\\Seen)"
            } else {
                "-FLAGS.SILENT (\\Seen)"
            };
            self.session
                .as_mut()
                .ok_or_else(|| "Not connected to the mail server.".to_string())?
                .uid_store(key.uid, query)
        })();
        match result {
            Ok(()) => {
                self.emit(WorkerEvent::FlagChanged {
                    key: key.clone(),
                    seen: Some(seen),
                    flagged: None,
                });
                self.update_selected_folder_counts(&key.folder);
            }
            Err(error) => self.operation_error(error),
        }
    }

    fn mark_flagged(&mut self, key: &MsgKey, flagged: bool) {
        let result = (|| -> Result<(), String> {
            self.ensure_session()?;
            self.ensure_selected(&key.folder)?;
            let query = if flagged {
                "+FLAGS.SILENT (\\Flagged)"
            } else {
                "-FLAGS.SILENT (\\Flagged)"
            };
            self.session
                .as_mut()
                .ok_or_else(|| "Not connected to the mail server.".to_string())?
                .uid_store(key.uid, query)
        })();
        match result {
            Ok(()) => self.emit(WorkerEvent::FlagChanged {
                key: key.clone(),
                seen: None,
                flagged: Some(flagged),
            }),
            Err(error) => self.operation_error(error),
        }
    }

    fn remove_from_uid_cache(&mut self, folder: &str, uid: u32) {
        if let Some(list) = self.uids.get_mut(folder) {
            let before = list.len();
            list.retain(|existing| *existing != uid);
            if list.len() != before {
                if let Some(loaded) = self.loaded.get_mut(folder) {
                    *loaded = loaded.saturating_sub(1);
                }
            }
        }
    }

    fn delete_from_selected(&mut self, uid: u32) -> Result<(), String> {
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| "Not connected to the mail server.".to_string())?;
        session.uid_store(uid, "+FLAGS.SILENT (\\Deleted)")?;
        if self.supports_uidplus {
            if session.uid_expunge(uid).is_err() {
                session.expunge()?;
            }
        } else {
            session.expunge()?;
        }
        Ok(())
    }

    fn move_message(
        &mut self,
        key: &MsgKey,
        target_folder: &str,
        target_kind: FolderKind,
    ) -> Result<(), String> {
        if key.folder == target_folder {
            return Err(format!(
                "This message is already in {}.",
                folder_display_name(target_folder, target_kind, None)
            ));
        }
        self.ensure_session()?;
        self.ensure_selected(&key.folder)?;
        {
            let session = self
                .session
                .as_mut()
                .ok_or_else(|| "Not connected to the mail server.".to_string())?;
            if self.supports_move {
                session.uid_mv(key.uid, target_folder)?;
            } else {
                session.uid_copy(key.uid, target_folder)?;
                session.uid_store(key.uid, "+FLAGS.SILENT (\\Deleted)")?;
                if self.supports_uidplus {
                    if session.uid_expunge(key.uid).is_err() {
                        session.expunge()?;
                    }
                } else {
                    session.expunge()?;
                }
            }
        }
        self.remove_from_uid_cache(&key.folder, key.uid);
        // The new copy has a new UID; make sure the next target load searches again.
        self.uids.remove(target_folder);
        self.loaded.remove(target_folder);
        self.emit(WorkerEvent::MessageMoved {
            key: key.clone(),
            target_folder: target_folder.to_string(),
            target_kind,
        });
        self.update_selected_folder_counts(&key.folder);
        self.update_folder_counts_via_status(target_folder);
        Ok(())
    }

    fn move_to_kind(&mut self, key: &MsgKey, kind: MoveKind) {
        let result = (|| -> Result<(), String> {
            self.ensure_session()?;
            let target_kind = match kind {
                MoveKind::Trash => FolderKind::Trash,
                MoveKind::Spam => FolderKind::Spam,
                MoveKind::Inbox => FolderKind::Inbox,
                MoveKind::Archive => FolderKind::Archive,
            };
            let target = self.ensure_special_folder(target_kind)?;
            self.move_message(key, &target.name, target_kind)
        })();
        if let Err(error) = result {
            self.operation_error(error);
        }
    }

    fn move_to_folder(&mut self, key: &MsgKey, folder: &str) {
        let Some(target) = self.folders.iter().find(|f| f.name == folder).cloned() else {
            self.operation_error("The destination folder is no longer available.");
            return;
        };
        if let Err(error) = self.move_message(key, &target.name, target.kind) {
            self.operation_error(error);
        }
    }

    fn delete_forever(&mut self, key: &MsgKey) {
        let result = (|| -> Result<(), String> {
            self.ensure_session()?;
            self.ensure_selected(&key.folder)?;
            self.delete_from_selected(key.uid)?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.remove_from_uid_cache(&key.folder, key.uid);
                self.emit(WorkerEvent::MessageDeleted { key: key.clone() });
                self.update_selected_folder_counts(&key.folder);
            }
            Err(error) => self.operation_error(error),
        }
    }

    // -----------------------------------------------------------------------
    // Sending and drafts
    // -----------------------------------------------------------------------

    fn save_to_sent(&mut self, raw: &[u8]) -> Result<(), String> {
        self.ensure_session()?;
        let sent_name = find_special_folder(&self.folders, FolderKind::Sent)
            .map(|f| f.name.clone())
            .or_else(|| {
                self.folders
                    .iter()
                    .find(|f| {
                        matches!(
                            f.display_name.to_ascii_lowercase().as_str(),
                            "sent" | "sent mail" | "sent items" | "sent messages"
                        )
                    })
                    .map(|f| f.name.clone())
            })
            .ok_or_else(|| "No Sent folder was found, so the sent copy was not saved.".to_string())?;
        self.session
            .as_mut()
            .ok_or_else(|| "Not connected to the mail server.".to_string())?
            .append(&sent_name, raw, false)?;
        Ok(())
    }

    fn handle_send(&mut self, mail: &OutgoingMail) {
        let result = (|| -> Result<SendOutcome, String> {
            let (secret, oauth) = self.credential()?;
            let raw = smtp::send(&self.account, &secret, oauth, mail)?;
            let (saved_to_sent, warning) = match self.save_to_sent(&raw) {
                Ok(()) => (true, None),
                Err(error) => (
                    false,
                    Some(format!("The message was sent, but the Sent copy could not be saved: {error}")),
                ),
            };
            Ok(SendOutcome {
                saved_to_sent,
                warning,
            })
        })();
        let saved_to_sent = matches!(&result, Ok(outcome) if outcome.saved_to_sent);
        self.emit(WorkerEvent::SendFinished {
            account_id: self.account.id.clone(),
            result,
        });
        if saved_to_sent {
            if let Some(sent) = find_special_folder(&self.folders, FolderKind::Sent).map(|f| f.name.clone()) {
                self.load_folder(&sent, true);
            }
        }
    }

    fn handle_draft(&mut self, mail: &OutgoingMail) {
        let result = (|| -> Result<(), String> {
            let raw = smtp::draft_bytes(&self.account, mail)?;
            self.ensure_session()?;
            let drafts = self.ensure_special_folder(FolderKind::Drafts)?;
            self.session
                .as_mut()
                .ok_or_else(|| "Not connected to the mail server.".to_string())?
                .append(&drafts.name, &raw, true)?;
            Ok(())
        })();
        let ok = result.is_ok();
        self.emit(WorkerEvent::DraftFinished {
            account_id: self.account.id.clone(),
            result,
        });
        if ok {
            if let Some(drafts) = find_special_folder(&self.folders, FolderKind::Drafts).map(|f| f.name.clone()) {
                self.load_folder(&drafts, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_kinds_used_by_move_are_stable() {
        // A small guard that move targets and special folder lookups stay aligned.
        assert_eq!(FolderKind::Trash.label(), "Trash");
        assert_eq!(FolderKind::Spam.label(), "Spam");
        assert_eq!(FolderKind::Archive.label(), "Archive");
    }
}
