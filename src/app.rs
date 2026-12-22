use crate::mail::worker::{self, MoveKind, WorkerCommand, WorkerEvent, WorkerHandle};
use crate::model::*;
use crate::oauth::{self, OAuthIdentity};
use crate::theme::ToastKind;
use crate::util;
use crate::vault::{OAuthClient, OAuthClients, Vault};
use eframe::egui::Context;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    FirstRun,
    Locked,
    Unlocked,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AddMethod {
    OAuth,
    Password,
}

#[derive(Default)]
pub struct AccountFolders {
    pub folders: Vec<Folder>,
    pub loaded: bool,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct FolderCache {
    pub messages: Vec<MessageSummary>,
    pub loaded: bool,
    pub loading: bool,
    pub loading_more: bool,
    pub has_more: bool,
    pub total: u32,
    pub error: Option<String>,
}

pub enum BodyState {
    Loading,
    Loaded(MessageBody),
    Error(String),
}

#[derive(Clone)]
pub struct Toast {
    pub kind: ToastKind,
    pub text: String,
    pub created: Instant,
}

#[derive(Clone)]
pub enum ConfirmAction {
    DeleteForever(MsgKey),
    RemoveAccount(String),
    DiscardCompose,
}

pub struct AddAccountState {
    pub provider: Provider,
    pub method: AddMethod,
    pub display_name: String,
    pub email: String,
    pub password: String,
    pub username: String,
    pub imap_host: String,
    pub imap_port: String,
    pub imap_sec: Security,
    pub smtp_host: String,
    pub smtp_port: String,
    pub smtp_sec: Security,
    pub accept_invalid_certs: bool,
    pub show_servers: bool,
    pub client_id: String,
    pub client_secret: String,
    pub show_client_secret: bool,
    pub show_help: bool,
    pub error: Option<String>,
    pub oauth_rx: Option<Receiver<Result<OAuthIdentity, String>>>,
    pub oauth_started: Option<Instant>,
}

impl AddAccountState {
    pub fn new(oauth: &OAuthClients) -> Self {
        let mut state = Self {
            provider: Provider::Google,
            method: AddMethod::Password,
            display_name: String::new(),
            email: String::new(),
            password: String::new(),
            username: String::new(),
            imap_host: String::new(),
            imap_port: String::new(),
            imap_sec: Security::Tls,
            smtp_host: String::new(),
            smtp_port: String::new(),
            smtp_sec: Security::StartTls,
            accept_invalid_certs: false,
            show_servers: false,
            client_id: String::new(),
            client_secret: String::new(),
            show_client_secret: false,
            show_help: false,
            error: None,
            oauth_rx: None,
            oauth_started: None,
        };
        state.set_provider(Provider::Google, oauth);
        state
    }

    pub fn set_provider(&mut self, provider: Provider, oauth: &OAuthClients) {
        self.provider = provider;
        self.method = AddMethod::Password;
        self.display_name.clear();
        self.email.clear();
        self.password.clear();
        self.username.clear();
        self.error = None;
        self.oauth_rx = None;
        self.oauth_started = None;
        self.show_servers = false;
        self.show_help = false;
        self.apply_server_defaults(oauth);
        self.accept_invalid_certs = provider == Provider::Proton;
        self.show_client_secret = false;
    }

    pub fn apply_server_defaults(&mut self, oauth: &OAuthClients) {
        let email = self.email.trim().to_string();
        let (imap_host, imap_port, imap_sec) = self.provider.default_imap();
        let (smtp_host, smtp_port, smtp_sec) = self.provider.default_smtp(&email);
        self.imap_host = imap_host.to_string();
        self.imap_port = imap_port.to_string();
        self.imap_sec = imap_sec;
        self.smtp_host = smtp_host.to_string();
        self.smtp_port = smtp_port.to_string();
        self.smtp_sec = smtp_sec;
        if let Some(op) = self.provider.oauth_provider() {
            let client = oauth.get(op);
            self.client_id = client.client_id.clone();
            self.client_secret = client.client_secret.clone();
        } else {
            self.client_id.clear();
            self.client_secret.clear();
        }
    }

    pub fn oauth_pending(&self) -> bool {
        self.oauth_rx.is_some()
    }
}

pub struct ComposeState {
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<PathBuf>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub show_cc: bool,
    pub show_bcc: bool,
    pub sending: bool,
    pub saving_draft: bool,
    pub error: Option<String>,
    pub focus_to: bool,
}

impl ComposeState {
    pub fn new(account_id: String) -> Self {
        Self {
            account_id,
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            subject: String::new(),
            body: String::new(),
            attachments: Vec::new(),
            in_reply_to: None,
            references: None,
            show_cc: false,
            show_bcc: false,
            sending: false,
            saving_draft: false,
            error: None,
            focus_to: true,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.sending || self.saving_draft
    }

    pub fn has_content(&self) -> bool {
        !self.to.trim().is_empty()
            || !self.cc.trim().is_empty()
            || !self.bcc.trim().is_empty()
            || !self.subject.trim().is_empty()
            || !self.body.trim().is_empty()
            || !self.attachments.is_empty()
    }
}

pub struct App {
    pub vault: Arc<Mutex<Option<Vault>>>,
    pub vault_path: PathBuf,
    pub has_vault: bool,
    pub screen: Screen,
    pub master_input: String,
    pub master_confirm: String,
    pub auth_error: Option<String>,

    pub accounts: Vec<Account>,
    pub oauth_clients: OAuthClients,
    pub workers: HashMap<String, WorkerHandle>,
    pub events_tx: Sender<WorkerEvent>,
    pub events_rx: Receiver<WorkerEvent>,
    pub pending_refresh: HashSet<String>,

    pub folder_states: HashMap<String, AccountFolders>,
    pub caches: HashMap<(String, String), FolderCache>,
    pub bodies: HashMap<MsgKey, BodyState>,
    pub view: View,
    pub selected: Option<MsgKey>,
    pub search: String,
    pub sidebar_open: HashMap<String, bool>,

    pub add_account: Option<AddAccountState>,
    pub settings_open: bool,
    pub compose: Option<ComposeState>,
    pub confirm: Option<ConfirmAction>,
    pub toast: Option<Toast>,

    pub settings_pw_current: String,
    pub settings_pw_new: String,
    pub settings_pw_confirm: String,
    pub settings_pw_message: Option<(bool, String)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        let vault_path = Vault::default_path();
        let has_vault = Vault::exists(&vault_path);
        let (events_tx, events_rx) = mpsc::channel();
        Self {
            vault: Arc::new(Mutex::new(None)),
            vault_path,
            has_vault,
            screen: if has_vault {
                Screen::Locked
            } else {
                Screen::FirstRun
            },
            master_input: String::new(),
            master_confirm: String::new(),
            auth_error: None,
            accounts: Vec::new(),
            oauth_clients: OAuthClients::default(),
            workers: HashMap::new(),
            events_tx,
            events_rx,
            pending_refresh: HashSet::new(),
            folder_states: HashMap::new(),
            caches: HashMap::new(),
            bodies: HashMap::new(),
            view: View::Unified(FolderKind::Inbox),
            selected: None,
            search: String::new(),
            sidebar_open: HashMap::new(),
            add_account: None,
            settings_open: false,
            compose: None,
            confirm: None,
            toast: None,
            settings_pw_current: String::new(),
            settings_pw_new: String::new(),
            settings_pw_confirm: String::new(),
            settings_pw_message: None,
        }
    }

    // -----------------------------------------------------------------------
    // Vault unlock / lock
    // -----------------------------------------------------------------------

    pub fn create_vault(&mut self, ctx: &Context) {
        if self.master_input != self.master_confirm {
            self.auth_error = Some("The two master passwords do not match.".to_string());
            return;
        }
        match Vault::create(&self.vault_path, &self.master_input) {
            Ok(vault) => {
                if let Ok(mut guard) = self.vault.lock() {
                    *guard = Some(vault);
                }
                self.has_vault = true;
                self.after_unlock(ctx);
            }
            Err(error) => self.auth_error = Some(error),
        }
    }

    pub fn unlock_vault(&mut self, ctx: &Context) {
        if self.master_input.is_empty() {
            self.auth_error = Some("Enter your master password.".to_string());
            return;
        }
        match Vault::open(&self.vault_path, &self.master_input) {
            Ok(vault) => {
                if let Ok(mut guard) = self.vault.lock() {
                    *guard = Some(vault);
                }
                self.after_unlock(ctx);
            }
            Err(error) => self.auth_error = Some(error),
        }
    }

    fn after_unlock(&mut self, ctx: &Context) {
        let loaded = {
            let guard = match self.vault.lock() {
                Ok(guard) => guard,
                Err(_) => {
                    self.auth_error = Some("The local vault could not be opened.".to_string());
                    return;
                }
            };
            guard
                .as_ref()
                .map(|vault| (vault.data().accounts.clone(), vault.data().oauth.clone()))
        };
        let Some((accounts, oauth)) = loaded else {
            return;
        };
        self.accounts = accounts;
        self.oauth_clients = oauth;
        self.workers.clear();
        self.folder_states.clear();
        self.caches.clear();
        self.bodies.clear();
        self.pending_refresh.clear();
        self.selected = None;
        self.search.clear();
        self.sidebar_open.clear();
        self.compose = None;
        self.add_account = None;
        self.settings_open = false;
        self.confirm = None;
        self.view = View::Unified(FolderKind::Inbox);
        self.master_input.clear();
        self.master_confirm.clear();
        self.auth_error = None;
        self.screen = Screen::Unlocked;

        if demo_mode_enabled() {
            self.accounts.push(demo_account());
        }

        let accounts_copy = self.accounts.clone();
        for account in accounts_copy {
            self.start_worker(ctx, account);
        }
    }

    pub fn lock_vault(&mut self) {
        self.workers.clear();
        self.accounts.clear();
        self.folder_states.clear();
        self.caches.clear();
        self.bodies.clear();
        self.pending_refresh.clear();
        self.selected = None;
        self.search.clear();
        self.compose = None;
        self.add_account = None;
        self.settings_open = false;
        self.confirm = None;
        self.settings_pw_current.clear();
        self.settings_pw_new.clear();
        self.settings_pw_confirm.clear();
        self.settings_pw_message = None;
        if let Ok(mut guard) = self.vault.lock() {
            *guard = None;
        }
        self.master_input.clear();
        self.master_confirm.clear();
        self.auth_error = None;
        self.has_vault = Vault::exists(&self.vault_path);
        self.screen = if self.has_vault {
            Screen::Locked
        } else {
            Screen::FirstRun
        };
        self.view = View::Unified(FolderKind::Inbox);
    }

    // -----------------------------------------------------------------------
    // Accounts and workers
    // -----------------------------------------------------------------------

    fn start_worker(&mut self, ctx: &Context, account: Account) {
        self.folder_states
            .entry(account.id.clone())
            .or_insert_with(|| AccountFolders {
                loading: true,
                ..Default::default()
            });
        if account.demo {
            self.seed_demo_data(&account);
            return;
        }
        self.pending_refresh.insert(account.id.clone());
        match worker::spawn(
            account.clone(),
            self.vault.clone(),
            self.events_tx.clone(),
            ctx.clone(),
        ) {
            Ok(handle) => {
                handle.send(WorkerCommand::RefreshAll);
                self.workers.insert(account.id.clone(), handle);
            }
            Err(error) => {
                self.pending_refresh.remove(&account.id);
                if let Some(state) = self.folder_states.get_mut(&account.id) {
                    state.loading = false;
                    state.error = Some(error.clone());
                }
                self.toast(ToastKind::Error, error);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Demo mode (MAILDESK_DEMO=1): in-memory sample mailbox, no network
    // -----------------------------------------------------------------------

    fn seed_demo_data(&mut self, account: &Account) {
        let id = &account.id;
        let now = chrono::Utc::now().timestamp();
        let inbox = "Inbox".to_string();
        let sent = "Sent".to_string();
        let drafts = "Drafts".to_string();
        let archive = "Archive".to_string();

        let demo = |kind: FolderKind,
                    name: &str,
                    unread: u32,
                    total: u32|
                -> Folder {
            Folder {
                name: name.to_string(),
                display_name: name.to_string(),
                kind,
                unread,
                total,
            }
        };

        self.folder_states.insert(
            id.clone(),
            AccountFolders {
                folders: vec![
                    demo(FolderKind::Inbox, "Inbox", 2, 8),
                    demo(FolderKind::Sent, "Sent", 0, 2),
                    demo(FolderKind::Drafts, "Drafts", 0, 1),
                    demo(FolderKind::Archive, "Archive", 0, 1),
                    demo(FolderKind::Spam, "Spam", 0, 0),
                    demo(FolderKind::Trash, "Trash", 0, 0),
                ],
                loaded: true,
                loading: false,
                error: None,
            },
        );

        fn summary(
            id: &str,
            folder: &str,
            kind: FolderKind,
            uid: u32,
            from_name: &str,
            from_email: &str,
            to: &str,
            subject: &str,
            age_secs: i64,
            seen: bool,
            flagged: bool,
        ) -> MessageSummary {
            MessageSummary {
                key: MsgKey {
                    account_id: id.to_string(),
                    folder: folder.to_string(),
                    uid,
                },
                folder_kind: kind,
                subject: subject.to_string(),
                from_name: from_name.to_string(),
                from_email: from_email.to_string(),
                to: to.to_string(),
                // date_ts carries the age in seconds; the caller converts it
                // to an absolute timestamp relative to `now`.
                date_ts: age_secs,
                seen,
                flagged,
                answered: seen,
                size: 1_024,
                message_id: format!("<demo-{uid}@maildesk.example>"),
            }
        }

        let inbox_msgs = vec![
            summary(id, &inbox, FolderKind::Inbox, 101, "GitHub", "notifications@github.com", "demo@maildesk.example", "ci: your PR #4821 passed all checks", 40 * 60, false, true),
            summary(id, &inbox, FolderKind::Inbox, 100, "Figma", "hello@figma.com", "demo@maildesk.example", "Design review: Maildesk mobile screens", 2 * 3600, false, false),
            summary(id, &inbox, FolderKind::Inbox, 99, "Stripe", "receipts@stripe.com", "demo@maildesk.example", "Your receipt for Maildesk Pro (DEMO)", 5 * 3600, true, false),
            summary(id, &inbox, FolderKind::Inbox, 98, "Notion", "team@makenotion.com", "demo@maildesk.example", "Weekly summary: 4 pages updated", 26 * 3600, true, false),
            summary(id, &inbox, FolderKind::Inbox, 97, "Linear", "notifications@linear.app", "demo@maildesk.example", "Your sprint \"Maildesk 0.2\" is 80% complete", 30 * 3600, true, false),
            summary(id, &inbox, FolderKind::Inbox, 96, "GitHub", "notifications@github.com", "demo@maildesk.example", "security: a new advisory was published (DEMO)", 50 * 3600, true, false),
            summary(id, &inbox, FolderKind::Inbox, 95, "Airbnb", "no-reply@airbnb.com", "demo@maildesk.example", "Your trip to Lisbon is confirmed", 72 * 3600, true, false),
            summary(id, &inbox, FolderKind::Inbox, 94, "GitHub", "notifications@github.com", "demo@maildesk.example", "release: maildesk v0.1.0 was published", 80 * 3600, true, false),
        ];

        let cache = self.caches.entry((id.clone(), inbox.clone())).or_default();
        cache.loaded = true;
        cache.loading = false;
        cache.loading_more = false;
        cache.has_more = false;
        cache.total = inbox_msgs.len() as u32;
        cache.messages = inbox_msgs
            .iter()
            .map(|m| {
                let mut m = m.clone();
                m.date_ts = now - m.date_ts;
                m
            })
            .collect();

        // A couple of sample messages in the other folders, so the sidebar
        // counts and the individual-folder views are not empty.
        let extra: Vec<(String, Vec<MessageSummary>)> = vec![
            (
                sent.clone(),
                vec![
                    {
                        let m = summary(id, &sent, FolderKind::Sent, 200, "", "", "Ada Lovelace <ada@example.com>", "Re: onboarding for the design system", 24 * 3600, true, false);
                        let mut m = m.clone(); m.date_ts = now - 24 * 3600; m
                    },
                ],
            ),
            (
                drafts.clone(),
                vec![
                    {
                        let m = summary(id, &drafts, FolderKind::Drafts, 300, "", "", "", "Roadmap for Q1", 12 * 3600, true, false);
                        let mut m = m.clone(); m.date_ts = now - 12 * 3600; m
                    },
                ],
            ),
            (
                archive.clone(),
                vec![
                    {
                        let m = summary(id, &archive, FolderKind::Archive, 400, "The Developer Newsletter", "news@example.com", "demo@maildesk.example", "Developer tools: monthly digest (DEMO)", 90 * 3600, true, false);
                        let mut m = m.clone(); m.date_ts = now - 90 * 3600; m
                    },
                ],
            ),
        ];
        for (folder, messages) in extra {
            let cache = self.caches.entry((id.clone(), folder.clone())).or_default();
            cache.loaded = true;
            cache.total = messages.len() as u32;
            cache.messages = messages;
        }

        // Preload a body for the most recent inbox message so the right pane
        // shows content immediately.
        let sel_key = MsgKey {
            account_id: id.clone(),
            folder: inbox.clone(),
            uid: 101,
        };
        self.bodies.insert(
            sel_key.clone(),
            BodyState::Loaded(MessageBody {
                key: sel_key.clone(),
                subject: "ci: your PR #4821 passed all checks".to_string(),
                from_name: "GitHub".to_string(),
                from_email: "notifications@github.com".to_string(),
                to: vec!["demo@maildesk.example".to_string()],
                cc: vec![],
                date_ts: now - 40 * 60,
                text: "Your pull request #4821 (maildesk: Add offline search) was merged into main.\n\nAll 24 checks passed:\n  - cargo test: 312 tests passed\n  - cargo clippy: 0 warnings\n  - lints: clean\n\nMerged at 14:02 UTC.\n\n---\nThis is sample data. Maildesk demo mode (MAILDESK_DEMO=1) seeds a fake mailbox so you can explore the interface without connecting a real account.".to_string(),
                links: vec!["https://github.com/maildesk/maildesk/pull/4821".to_string()],
                remote_content_blocked: false,
                attachments: vec![],
                message_id: Some("<demo-101@maildesk.example>".to_string()),
                references: vec!["<demo-100@maildesk.example>".to_string()],
                html_only: false,
            }),
        );
        self.selected = Some(sel_key);
        self.view = View::Unified(FolderKind::Inbox);
    }

    pub fn refresh_all(&mut self) {
        let ids: Vec<String> = self.accounts.iter().map(|a| a.id.clone()).collect();
        for id in ids {
            if let Some(handle) = self.workers.get(&id) {
                self.pending_refresh.insert(id.clone());
                handle.send(WorkerCommand::RefreshAll);
            }
        }
    }

    pub fn is_refreshing(&self) -> bool {
        !self.pending_refresh.is_empty()
    }

    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn account_email(&self, id: &str) -> String {
        self.account(id)
            .map(|a| a.email.clone())
            .unwrap_or_else(|| "Unknown account".to_string())
    }

    fn save_account_to_vault(&self, account: &Account) -> Result<(), String> {
        let mut guard = self
            .vault
            .lock()
            .map_err(|_| "The local vault is locked.".to_string())?;
        let vault = guard
            .as_mut()
            .ok_or_else(|| "The local vault is locked.".to_string())?;
        vault.upsert_account(account.clone())
    }

    pub fn add_password_account(&mut self, ctx: &Context, form: &AddAccountState) -> Result<(), String> {
        let email = form.email.trim();
        if !looks_like_email(email) {
            return Err("Enter a valid email address.".to_string());
        }
        if form.password.is_empty() {
            return Err(if form.provider.requires_bridge() {
                "Enter the password shown in Proton Mail Bridge (Mailbox details).".to_string()
            } else {
                "Enter your password or app password.".to_string()
            });
        }
        if form.imap_host.trim().is_empty() {
            return Err("Enter the IMAP server host name.".to_string());
        }
        if form.smtp_host.trim().is_empty() {
            return Err("Enter the SMTP server host name.".to_string());
        }
        let imap_port: u16 = form
            .imap_port
            .trim()
            .parse()
            .map_err(|_| "The IMAP port must be a number between 1 and 65535.".to_string())?;
        let smtp_port: u16 = form
            .smtp_port
            .trim()
            .parse()
            .map_err(|_| "The SMTP port must be a number between 1 and 65535.".to_string())?;
        if imap_port == 0 || smtp_port == 0 {
            return Err("Ports must be between 1 and 65535.".to_string());
        }
        let account = Account::from_password(
            &form.display_name,
            email,
            form.provider,
            form.password.clone(),
            &form.imap_host,
            imap_port,
            form.imap_sec,
            &form.smtp_host,
            smtp_port,
            form.smtp_sec,
            &form.username,
            form.provider == Provider::Proton || form.accept_invalid_certs,
        );
        self.save_account_to_vault(&account)?;
        self.accounts.push(account.clone());
        self.folder_states.insert(
            account.id.clone(),
            AccountFolders {
                loading: true,
                ..Default::default()
            },
        );
        self.start_worker(ctx, account.clone());
        self.add_account = None;
        self.selected = None;
        self.view = View::Unified(FolderKind::Inbox);
        self.toast(
            ToastKind::Success,
            format!("Added {}. Syncing mail now…", account.email),
        );
        Ok(())
    }

    pub fn start_oauth(&mut self, ctx: &Context) -> Result<(), String> {
        let Some(form) = self.add_account.as_mut() else {
            return Err("The Add account window is not open.".to_string());
        };
        let provider = form
            .provider
            .oauth_provider()
            .ok_or_else(|| "This provider does not use OAuth in Maildesk.".to_string())?;
        let client_id = form.client_id.trim().to_string();
        if client_id.is_empty() {
            return Err("Enter the OAuth client ID.".to_string());
        }
        let client_secret = match provider {
            OAuthProvider::Google => form.client_secret.trim().to_string(),
            OAuthProvider::Microsoft => String::new(),
        };
        if provider == OAuthProvider::Google && client_secret.is_empty() {
            return Err("Enter the OAuth client secret for your Google desktop app.".to_string());
        }
        let client = OAuthClient {
            client_id,
            client_secret,
        };
        {
            let mut guard = self
                .vault
                .lock()
                .map_err(|_| "The local vault is locked.".to_string())?;
            let vault = guard
                .as_mut()
                .ok_or_else(|| "The local vault is locked.".to_string())?;
            vault.set_oauth_client(provider, client.clone())?;
        }
        *self.oauth_clients.get_mut(provider) = client.clone();
        let hint = form.email.trim().to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("maildesk-oauth".to_string())
            .spawn(move || {
                let result = oauth::authorize(provider, &client, &hint);
                let _ = tx.send(result);
            })
            .map_err(|e| format!("Could not start the sign-in thread: {e}"))?;
        form.oauth_rx = Some(rx);
        form.oauth_started = Some(Instant::now());
        form.error = None;
        ctx.request_repaint_after(Duration::from_millis(100));
        Ok(())
    }

    fn poll_oauth(&mut self, ctx: &Context) {
        let Some(form) = self.add_account.as_mut() else {
            return;
        };
        let Some(rx) = form.oauth_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                form.oauth_rx = None;
                form.oauth_started = None;
                let provider = form.provider;
                match result {
                    Ok(identity) => match self.finish_oauth(ctx, provider, identity) {
                        Ok(()) => {}
                        Err(error) => {
                            if let Some(form) = self.add_account.as_mut() {
                                form.error = Some(error);
                            }
                        }
                    },
                    Err(error) => {
                        if let Some(form) = self.add_account.as_mut() {
                            form.error = Some(error);
                        }
                    }
                }
                ctx.request_repaint();
            }
            Err(mpsc::TryRecvError::Empty) => {
                if form
                    .oauth_started
                    .map(|started| started.elapsed() > Duration::from_secs(310))
                    .unwrap_or(false)
                {
                    form.oauth_rx = None;
                    form.oauth_started = None;
                    form.error = Some("Sign-in timed out after 5 minutes. Try again.".to_string());
                } else {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                form.oauth_rx = None;
                form.oauth_started = None;
                form.error = Some("The sign-in process stopped before it finished.".to_string());
            }
        }
    }

    fn finish_oauth(
        &mut self,
        ctx: &Context,
        provider: Provider,
        identity: OAuthIdentity,
    ) -> Result<(), String> {
        let oauth_provider = provider
            .oauth_provider()
            .ok_or_else(|| "This provider does not support OAuth.".to_string())?;
        let account = Account::from_oauth(
            provider,
            &identity.email,
            &identity.name,
            oauth_provider,
            identity.access_token,
            identity.refresh_token,
            identity.expires_at,
        );
        self.save_account_to_vault(&account)?;
        self.accounts.push(account.clone());
        self.folder_states.insert(
            account.id.clone(),
            AccountFolders {
                loading: true,
                ..Default::default()
            },
        );
        self.start_worker(ctx, account.clone());
        self.add_account = None;
        self.selected = None;
        self.view = View::Unified(FolderKind::Inbox);
        self.toast(
            ToastKind::Success,
            format!("Signed in as {}. Syncing mail now…", account.email),
        );
        Ok(())
    }

    pub fn remove_account(&mut self, account_id: &str) {
        let email = self.account_email(account_id);
        self.workers.remove(account_id);
        self.accounts.retain(|a| a.id != account_id);
        self.pending_refresh.remove(account_id);
        self.folder_states.remove(account_id);
        self.caches.retain(|(acct, _), _| acct != account_id);
        self.bodies.retain(|key, _| key.account_id != account_id);
        if self
            .selected
            .as_ref()
            .is_some_and(|key| key.account_id == account_id)
        {
            self.selected = None;
        }
        let save_result = match self.vault.lock() {
            Ok(mut guard) => match guard.as_mut() {
                Some(vault) => vault.remove_account(account_id),
                None => Err("The local vault is locked.".to_string()),
            },
            Err(_) => Err("The local vault is locked.".to_string()),
        };
        if let View::Folder {
            account_id: view_account,
            ..
        } = &self.view
        {
            if view_account == account_id {
                self.view = View::Unified(FolderKind::Inbox);
            }
        }
        if let View::Starred(Some(view_account)) = &self.view {
            if view_account == account_id {
                self.view = View::Unified(FolderKind::Inbox);
            }
        }
        match save_result {
            Ok(()) => self.toast(ToastKind::Success, format!("Removed {email} from this device.")),
            Err(error) => self.toast(
                ToastKind::Error,
                format!("Removed {email} for this session, but the vault could not be saved: {error}"),
            ),
        }
        self.confirm = None;
    }

    // -----------------------------------------------------------------------
    // Events from workers
    // -----------------------------------------------------------------------

    pub fn process_events(&mut self) {
        let mut followups: Vec<(String, WorkerCommand)> = Vec::new();
        while let Ok(event) = self.events_rx.try_recv() {
            match event {
                WorkerEvent::Folders {
                    account_id,
                    folders,
                    refresh,
                } => {
                    if self.account(&account_id).is_none() {
                        continue;
                    }
                    self.pending_refresh.remove(&account_id);
                    if let Some(state) = self.folder_states.get_mut(&account_id) {
                        state.folders = folders;
                        state.loaded = true;
                        state.loading = false;
                        state.error = None;
                    }
                    if refresh {
                        self.caches.retain(|(acct, _), _| acct != &account_id);
                        self.bodies.retain(|key, _| key.account_id != account_id);
                        if self
                            .selected
                            .as_ref()
                            .is_some_and(|key| key.account_id == account_id)
                        {
                            self.selected = None;
                        }
                        if let View::Folder {
                            account_id: view_account,
                            folder,
                        } = &self.view
                        {
                            if view_account == &account_id {
                                let still_exists = self
                                    .folder_states
                                    .get(&account_id)
                                    .map(|state| state.folders.iter().any(|f| &f.name == folder))
                                    .unwrap_or(false);
                                if !still_exists {
                                    self.view = View::Unified(FolderKind::Inbox);
                                }
                            }
                        }
                    }
                }
                WorkerEvent::FolderStatus {
                    account_id,
                    folder,
                    unread,
                    total,
                } => {
                    if let Some(state) = self.folder_states.get_mut(&account_id) {
                        if let Some(entry) = state.folders.iter_mut().find(|f| f.name == folder) {
                            entry.unread = unread;
                            entry.total = total;
                        }
                    }
                }
                WorkerEvent::FolderError {
                    account_id,
                    folder,
                    message,
                } => {
                    if self.account(&account_id).is_none() {
                        continue;
                    }
                    match folder {
                        Some(folder) => {
                            if let Some(cache) = self
                                .caches
                                .get_mut(&(account_id.clone(), folder.clone()))
                            {
                                cache.loading = false;
                                cache.loading_more = false;
                                cache.loaded = false;
                                cache.error = Some(message);
                            }
                        }
                        None => {
                            self.pending_refresh.remove(&account_id);
                            if let Some(state) = self.folder_states.get_mut(&account_id) {
                                state.loading = false;
                                state.loaded = false;
                                state.error = Some(message.clone());
                            }
                            let email = self.account_email(&account_id);
                            self.toast(
                                ToastKind::Error,
                                format!("Could not load {email}: {message}"),
                            );
                        }
                    }
                }
                WorkerEvent::Messages {
                    account_id,
                    folder,
                    messages,
                    reset,
                    has_more,
                    total,
                } => {
                    if self.account(&account_id).is_none() {
                        continue;
                    }
                    let key_pair = (account_id.clone(), folder.clone());
                    let mut selected_gone = false;
                    {
                        let cache = self.caches.entry(key_pair).or_default();
                        cache.loading = false;
                        cache.loading_more = false;
                        cache.loaded = true;
                        cache.error = None;
                        cache.has_more = has_more;
                        cache.total = total;
                        if reset {
                            cache.messages = messages;
                        } else {
                            let existing: HashSet<MsgKey> =
                                cache.messages.iter().map(|m| m.key.clone()).collect();
                            for message in messages {
                                if !existing.contains(&message.key) {
                                    cache.messages.push(message);
                                }
                            }
                        }
                        cache.messages.sort_by(|a, b| {
                            b.date_ts
                                .cmp(&a.date_ts)
                                .then_with(|| b.key.uid.cmp(&a.key.uid))
                        });
                        if reset {
                            if let Some(selected) = &self.selected {
                                if selected.account_id == account_id
                                    && selected.folder == folder
                                    && !cache.messages.iter().any(|m| &m.key == selected)
                                {
                                    selected_gone = true;
                                }
                            }
                        }
                    }
                    if selected_gone {
                        self.selected = None;
                    }
                }
                WorkerEvent::Body { key, result } => {
                    let state = match result {
                        Ok(body) => BodyState::Loaded(body),
                        Err(error) => BodyState::Error(error),
                    };
                    self.bodies.insert(key, state);
                }
                WorkerEvent::FlagChanged { key, seen, flagged } => {
                    for cache in self.caches.values_mut() {
                        if let Some(message) = cache.messages.iter_mut().find(|m| m.key == key) {
                            if let Some(seen) = seen {
                                message.seen = seen;
                            }
                            if let Some(flagged) = flagged {
                                message.flagged = flagged;
                            }
                        }
                    }
                }
                WorkerEvent::MessageMoved {
                    key,
                    target_folder,
                    target_kind,
                } => {
                    self.remove_from_caches(&key);
                    if self.selected.as_ref() == Some(&key) {
                        self.selected = None;
                    }
                    let cache_key = (key.account_id.clone(), target_folder.clone());
                    if let Some(cache) = self.caches.get_mut(&cache_key) {
                        cache.loaded = false;
                        cache.loading = true;
                        cache.loading_more = false;
                        cache.error = None;
                        followups.push((
                            key.account_id.clone(),
                            WorkerCommand::LoadFolder {
                                folder: target_folder.clone(),
                                reset: true,
                            },
                        ));
                    }
                    let label = match target_kind {
                        FolderKind::Archive => "Message archived.".to_string(),
                        FolderKind::Trash => "Message moved to Trash.".to_string(),
                        FolderKind::Spam => "Message moved to Spam.".to_string(),
                        FolderKind::Inbox => "Message moved to Inbox.".to_string(),
                        FolderKind::Other => "Message moved.".to_string(),
                        FolderKind::Sent | FolderKind::Drafts => "Message moved.".to_string(),
                    };
                    self.toast(ToastKind::Success, label);
                }
                WorkerEvent::MessageDeleted { key } => {
                    self.remove_from_caches(&key);
                    if self.selected.as_ref() == Some(&key) {
                        self.selected = None;
                    }
                    self.bodies.remove(&key);
                    self.toast(ToastKind::Success, "Message deleted permanently.");
                }
                WorkerEvent::OperationError { message, .. } => {
                    self.toast(ToastKind::Error, message);
                }
                WorkerEvent::SendFinished { result, .. } => match result {
                    Ok(outcome) => {
                        self.compose = None;
                        if let Some(warning) = outcome.warning {
                            self.toast(ToastKind::Warning, warning);
                        } else {
                            self.toast(ToastKind::Success, "Message sent.");
                        }
                    }
                    Err(error) => {
                        if let Some(compose) = self.compose.as_mut() {
                            compose.sending = false;
                            compose.error = Some(error);
                        } else {
                            self.toast(ToastKind::Error, error);
                        }
                    }
                },
                WorkerEvent::DraftFinished { result, .. } => match result {
                    Ok(()) => {
                        self.compose = None;
                        self.toast(ToastKind::Success, "Draft saved to Drafts.");
                    }
                    Err(error) => {
                        if let Some(compose) = self.compose.as_mut() {
                            compose.saving_draft = false;
                            compose.error = Some(error);
                        } else {
                            self.toast(ToastKind::Error, error);
                        }
                    }
                },
                WorkerEvent::TokenUpdated {
                    account_id,
                    access_token,
                    refresh_token,
                    expires_at,
                } => {
                    if let Some(account) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let AuthMethod::OAuth {
                            access_token: stored_access,
                            refresh_token: stored_refresh,
                            expires_at: stored_expiry,
                            ..
                        } = &mut account.auth
                        {
                            *stored_access = Some(access_token.clone());
                            if let Some(new_refresh) = &refresh_token {
                                *stored_refresh = Some(new_refresh.clone());
                            }
                            *stored_expiry = expires_at;
                        }
                    }
                    let save_result = match self.vault.lock() {
                        Ok(mut guard) => match guard.as_mut() {
                            Some(vault) => vault.update_oauth_tokens(
                                &account_id,
                                &access_token,
                                refresh_token.as_deref(),
                                expires_at,
                            ),
                            None => Ok(()),
                        },
                        Err(_) => Ok(()),
                    };
                    if let Err(error) = save_result {
                        self.toast(
                            ToastKind::Error,
                            format!("Could not save the renewed sign-in: {error}"),
                        );
                    }
                }
            }
        }
        for (account_id, command) in followups {
            self.send_to(&account_id, command);
        }
    }

    fn remove_from_caches(&mut self, key: &MsgKey) {
        if let Some(cache) = self
            .caches
            .get_mut(&(key.account_id.clone(), key.folder.clone()))
        {
            let before = cache.messages.len();
            cache.messages.retain(|m| &m.key != key);
            if cache.messages.len() != before {
                cache.total = cache.total.saturating_sub(1);
            }
        }
    }

    pub fn send_to(&self, account_id: &str, command: WorkerCommand) {
        if let Some(handle) = self.workers.get(account_id) {
            handle.send(command);
        }
    }

    // -----------------------------------------------------------------------
    // Views and loading
    // -----------------------------------------------------------------------

    pub fn view_targets(&self) -> Vec<(String, String)> {
        match &self.view {
            View::Unified(kind) => {
                let mut targets = Vec::new();
                for (account_id, state) in &self.folder_states {
                    for folder in &state.folders {
                        if folder.kind == *kind {
                            targets.push((account_id.clone(), folder.name.clone()));
                        }
                    }
                }
                targets
            }
            View::Folder {
                account_id,
                folder,
            } => vec![(account_id.clone(), folder.clone())],
            View::Starred(_) => Vec::new(),
        }
    }

    pub fn ensure_view_loaded(&mut self) {
        let targets = self.view_targets();
        for (account_id, folder) in targets {
            let key = (account_id.clone(), folder.clone());
            let should_load = {
                let cache = self.caches.entry(key).or_default();
                if !cache.loaded && !cache.loading && cache.error.is_none() {
                    cache.loading = true;
                    true
                } else {
                    false
                }
            };
            if should_load {
                self.send_to(
                    &account_id,
                    WorkerCommand::LoadFolder {
                        folder,
                        reset: true,
                    },
                );
            }
        }
    }

    pub fn reload_folder(&mut self, account_id: &str, folder: &str) {
        let cache = self
            .caches
            .entry((account_id.to_string(), folder.to_string()))
            .or_default();
        cache.error = None;
        cache.loaded = false;
        cache.loading = true;
        cache.loading_more = false;
        self.send_to(
            account_id,
            WorkerCommand::LoadFolder {
                folder: folder.to_string(),
                reset: true,
            },
        );
    }

    pub fn load_more_view(&mut self) {
        let targets = self.view_targets();
        for (account_id, folder) in targets {
            let should_load = {
                let cache = self
                    .caches
                    .entry((account_id.clone(), folder.clone()))
                    .or_default();
                if cache.has_more && !cache.loading_more && !cache.loading {
                    cache.loading_more = true;
                    true
                } else {
                    false
                }
            };
            if should_load {
                self.send_to(
                    &account_id,
                    WorkerCommand::LoadFolder {
                        folder,
                        reset: false,
                    },
                );
            }
        }
    }

    pub fn view_has_more(&self) -> bool {
        self.view_targets().iter().any(|(account_id, folder)| {
            self.caches
                .get(&(account_id.clone(), folder.clone()))
                .map(|cache| cache.has_more)
                .unwrap_or(false)
        })
    }

    pub fn view_loading_more(&self) -> bool {
        self.view_targets().iter().any(|(account_id, folder)| {
            self.caches
                .get(&(account_id.clone(), folder.clone()))
                .map(|cache| cache.loading_more)
                .unwrap_or(false)
        })
    }

    pub fn view_loading(&self) -> bool {
        let targets = self.view_targets();
        !targets.is_empty()
            && targets.iter().all(|(account_id, folder)| {
                self.caches
                    .get(&(account_id.clone(), folder.clone()))
                    .map(|cache| cache.loading && cache.messages.is_empty())
                    .unwrap_or(true)
            })
    }

    pub fn view_error(&self) -> Option<(String, String)> {
        for (account_id, folder) in self.view_targets() {
            if let Some(cache) = self.caches.get(&(account_id.clone(), folder.clone())) {
                if let Some(error) = &cache.error {
                    return Some((account_id, error.clone()));
                }
            }
        }
        None
    }

    pub fn messages_for_view(&self) -> Vec<MessageSummary> {
        let mut messages: Vec<MessageSummary> = match &self.view {
            View::Unified(_kind) => {
                let mut out = Vec::new();
                for (account_id, folder) in self.view_targets() {
                    if let Some(cache) = self.caches.get(&(account_id, folder)) {
                        out.extend(cache.messages.iter().cloned());
                    }
                }
                out
            }
            View::Folder {
                account_id,
                folder,
            } => self
                .caches
                .get(&(account_id.clone(), folder.clone()))
                .map(|cache| cache.messages.clone())
                .unwrap_or_default(),
            View::Starred(account_filter) => {
                let mut out = Vec::new();
                for ((account_id, _), cache) in &self.caches {
                    if account_filter
                        .as_ref()
                        .map(|wanted| wanted == account_id)
                        .unwrap_or(true)
                    {
                        out.extend(cache.messages.iter().filter(|m| m.flagged).cloned());
                    }
                }
                dedupe_summaries(out)
            }
        };
        messages.sort_by(|a, b| b.date_ts.cmp(&a.date_ts).then_with(|| b.key.uid.cmp(&a.key.uid)));
        messages
    }

    pub fn filtered_messages(&self) -> Vec<MessageSummary> {
        let query = self.search.trim().to_lowercase();
        let messages = self.messages_for_view();
        if query.is_empty() {
            return messages;
        }
        messages
            .into_iter()
            .filter(|m| {
                m.subject.to_lowercase().contains(&query)
                    || m.from_name.to_lowercase().contains(&query)
                    || m.from_email.to_lowercase().contains(&query)
                    || m.to.to_lowercase().contains(&query)
            })
            .collect()
    }

    pub fn open_view(&mut self, view: View) {
        if self.view == view {
            return;
        }
        self.view = view;
        if let Some(selected) = &self.selected {
            if !self.messages_for_view().iter().any(|m| &m.key == selected) {
                self.selected = None;
            }
        }
    }

    pub fn unified_unread(&self, kind: FolderKind) -> u32 {
        self.folder_states
            .values()
            .flat_map(|state| state.folders.iter())
            .filter(|folder| folder.kind == kind)
            .map(|folder| folder.unread)
            .sum()
    }

    pub fn starred_count(&self) -> u32 {
        dedupe_summaries(
            self.caches
                .values()
                .flat_map(|cache| cache.messages.iter().filter(|m| m.flagged).cloned())
                .collect(),
        )
        .len() as u32
    }

    pub fn unified_account_count(&self) -> usize {
        self.accounts.len()
    }

    // -----------------------------------------------------------------------
    // Selecting and acting on messages
    // -----------------------------------------------------------------------

    pub fn find_summary(&self, key: &MsgKey) -> Option<MessageSummary> {
        self.caches
            .get(&(key.account_id.clone(), key.folder.clone()))
            .and_then(|cache| cache.messages.iter().find(|m| &m.key == key).cloned())
    }

    pub fn selected_summary(&self) -> Option<MessageSummary> {
        self.selected.as_ref().and_then(|key| self.find_summary(key))
    }

    pub fn select_message(&mut self, key: MsgKey) {
        if self.selected.as_ref() == Some(&key) {
            return;
        }
        self.selected = Some(key.clone());
        let summary = self.find_summary(&key);
        if !self.bodies.contains_key(&key) {
            self.bodies.insert(key.clone(), BodyState::Loading);
            self.send_to(
                &key.account_id,
                WorkerCommand::LoadBody { key: key.clone() },
            );
        }
        if let Some(summary) = summary {
            if !summary.seen {
                self.send_to(
                    &key.account_id,
                    WorkerCommand::MarkSeen {
                        key: key.clone(),
                        seen: true,
                    },
                );
            }
        }
    }

    pub fn toggle_star(&mut self, key: &MsgKey, starred: bool) {
        self.send_to(
            &key.account_id,
            WorkerCommand::MarkFlagged {
                key: key.clone(),
                flagged: starred,
            },
        );
    }

    pub fn mark_unread(&mut self, key: &MsgKey) {
        self.send_to(
            &key.account_id,
            WorkerCommand::MarkSeen {
                key: key.clone(),
                seen: false,
            },
        );
    }

    pub fn move_message(&mut self, key: &MsgKey, kind: MoveKind) {
        self.send_to(
            &key.account_id,
            WorkerCommand::MoveToKind {
                key: key.clone(),
                kind,
            },
        );
    }

    pub fn move_message_to_folder(&mut self, key: &MsgKey, folder: &str) {
        self.send_to(
            &key.account_id,
            WorkerCommand::MoveToFolder {
                key: key.clone(),
                folder: folder.to_string(),
            },
        );
    }

    // -----------------------------------------------------------------------
    // Compose
    // -----------------------------------------------------------------------

    pub fn open_new_compose(&mut self) {
        let account_id = self
            .selected
            .as_ref()
            .and_then(|key| self.account(&key.account_id))
            .map(|a| a.id.clone())
            .or_else(|| self.accounts.first().map(|a| a.id.clone()));
        let Some(account_id) = account_id else {
            self.toast(
                ToastKind::Info,
                "Add a mail account before you write a message.",
            );
            return;
        };
        self.compose = Some(ComposeState::new(account_id));
    }

    pub fn close_compose_requested(&mut self) {
        let should_confirm = self
            .compose
            .as_ref()
            .map(|c| !c.is_busy() && c.has_content())
            .unwrap_or(false);
        if should_confirm {
            self.confirm = Some(ConfirmAction::DiscardCompose);
        } else if self.compose.as_ref().map(|c| !c.is_busy()).unwrap_or(true) {
            self.compose = None;
        }
    }

    fn body_for_selected(&self) -> Option<MessageBody> {
        let key = self.selected.as_ref()?;
        match self.bodies.get(key) {
            Some(BodyState::Loaded(body)) => Some(body.clone()),
            _ => None,
        }
    }

    pub fn start_reply(&mut self, reply_all: bool) {
        let Some(body) = self.body_for_selected() else {
            return;
        };
        let Some(summary) = self.selected_summary() else {
            return;
        };
        let Some(account) = self.account(&summary.key.account_id).cloned() else {
            return;
        };
        let own = account.email.to_ascii_lowercase();
        let mut to: Vec<String> = Vec::new();
        let mut cc: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let add = |list: &mut Vec<String>, raw: &str, seen: &mut HashSet<String>, skip_own: bool| {
            let email = extract_email(raw).to_ascii_lowercase();
            if email.is_empty() || seen.contains(&email) {
                return;
            }
            if skip_own && email == own {
                return;
            }
            seen.insert(email);
            list.push(raw.to_string());
        };

        let sender = if !body.from_email.trim().is_empty() {
            if body.from_name.trim().is_empty() {
                body.from_email.clone()
            } else {
                format!("{} <{}>", body.from_name, body.from_email)
            }
        } else if !summary.from_email.trim().is_empty() {
            if summary.from_name.trim().is_empty() {
                summary.from_email.clone()
            } else {
                format!("{} <{}>", summary.from_name, summary.from_email)
            }
        } else {
            String::new()
        };

        if !sender.is_empty() {
            add(&mut to, &sender, &mut seen, true);
        }
        if to.is_empty() {
            for raw in &body.to {
                add(&mut to, raw, &mut seen, true);
            }
        }
        if reply_all {
            for raw in &body.to {
                add(&mut to, raw, &mut seen, true);
            }
            for raw in &body.cc {
                add(&mut cc, raw, &mut seen, true);
            }
        }

        let mut compose = ComposeState::new(account.id);
        compose.to = to.join(", ");
        compose.cc = cc.join(", ");
        compose.show_cc = !compose.cc.is_empty();
        compose.subject = util::reply_subject(&body.subject);
        let date = util::format_full_date(if body.date_ts > 0 {
            body.date_ts
        } else {
            summary.date_ts
        });
        let sender_name = if body.from_name.trim().is_empty() {
            if !summary.from_name.trim().is_empty() {
                summary.from_name.clone()
            } else {
                summary.from_email.clone()
            }
        } else {
            body.from_name.clone()
        };
        let sender_email = if body.from_email.trim().is_empty() {
            summary.from_email.clone()
        } else {
            body.from_email.clone()
        };
        compose.body = format!(
            "\n\nOn {date}, {sender_name} <{sender_email}> wrote:\n{}",
            util::quote_body(&body.text)
        );
        compose.in_reply_to = body.in_reply_to_header();
        compose.references = body.references_header();
        compose.focus_to = !reply_all && compose.to.is_empty();
        self.compose = Some(compose);
    }

    pub fn start_forward(&mut self) {
        let Some(body) = self.body_for_selected() else {
            return;
        };
        let Some(summary) = self.selected_summary() else {
            return;
        };
        let account_id = summary.key.account_id.clone();
        let mut compose = ComposeState::new(account_id);
        compose.subject = util::forward_subject(&body.subject);
        let date = util::format_full_date(if body.date_ts > 0 {
            body.date_ts
        } else {
            summary.date_ts
        });
        let from = if body.from_name.trim().is_empty() {
            body.from_email.clone()
        } else {
            format!("{} <{}>", body.from_name, body.from_email)
        };
        compose.body = format!(
            "\n\n---------- Forwarded message ----------\nFrom: {from}\nDate: {date}\nSubject: {}\nTo: {}\n\n{}",
            body.subject,
            body.to.join(", "),
            body.text
        );
        compose.focus_to = true;
        self.compose = Some(compose);
    }

    fn compose_to_mail(&self, compose: &ComposeState, require_recipient: bool) -> Result<OutgoingMail, String> {
        if self.account(&compose.account_id).is_none() {
            return Err("Choose a sending account.".to_string());
        }
        let to = split_addresses(&compose.to);
        let cc = split_addresses(&compose.cc);
        let bcc = split_addresses(&compose.bcc);
        for (label, list) in [("To", &to), ("Cc", &cc), ("Bcc", &bcc)] {
            for address in list {
                if !looks_like_email(address) {
                    return Err(format!("{label} address is not valid: “{address}”"));
                }
            }
        }
        if require_recipient && to.is_empty() && cc.is_empty() && bcc.is_empty() {
            return Err("Add at least one recipient in To, Cc or Bcc.".to_string());
        }
        Ok(OutgoingMail {
            account_id: compose.account_id.clone(),
            to,
            cc,
            bcc,
            subject: compose.subject.clone(),
            body: compose.body.clone(),
            attachments: compose.attachments.clone(),
            in_reply_to: compose.in_reply_to.clone(),
            references: compose.references.clone(),
        })
    }

    pub fn send_compose(&mut self) {
        let Some(compose) = self.compose.as_ref() else {
            return;
        };
        if compose.is_busy() {
            return;
        }
        match self.compose_to_mail(compose, true) {
            Ok(mail) => {
                let account_id = compose.account_id.clone();
                if let Some(compose) = self.compose.as_mut() {
                    compose.sending = true;
                    compose.saving_draft = false;
                    compose.error = None;
                }
                self.send_to(&account_id, WorkerCommand::Send { mail });
            }
            Err(error) => {
                if let Some(compose) = self.compose.as_mut() {
                    compose.error = Some(error);
                }
            }
        }
    }

    pub fn save_draft(&mut self) {
        let Some(compose) = self.compose.as_ref() else {
            return;
        };
        if compose.is_busy() {
            return;
        }
        match self.compose_to_mail(compose, false) {
            Ok(mail) => {
                let account_id = compose.account_id.clone();
                if let Some(compose) = self.compose.as_mut() {
                    compose.saving_draft = true;
                    compose.sending = false;
                    compose.error = None;
                }
                self.send_to(&account_id, WorkerCommand::SaveDraft { mail });
            }
            Err(error) => {
                if let Some(compose) = self.compose.as_mut() {
                    compose.error = Some(error);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Settings and toasts
    // -----------------------------------------------------------------------

    pub fn change_master_password(&mut self) {
        if self.settings_pw_new != self.settings_pw_confirm {
            self.settings_pw_message = Some((false, "The two new passwords do not match.".to_string()));
            return;
        }
        let result = match self.vault.lock() {
            Ok(mut guard) => match guard.as_mut() {
                Some(vault) => vault.change_master_password(&self.settings_pw_current, &self.settings_pw_new),
                None => Err("The local vault is locked.".to_string()),
            },
            Err(_) => Err("The local vault is locked.".to_string()),
        };
        match result {
            Ok(()) => {
                self.settings_pw_current.clear();
                self.settings_pw_new.clear();
                self.settings_pw_confirm.clear();
                self.settings_pw_message = Some((
                    true,
                    "Master password changed. The vault was re-encrypted.".to_string(),
                ));
            }
            Err(error) => self.settings_pw_message = Some((false, error)),
        }
    }

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toast = Some(Toast {
            kind,
            text: text.into(),
            created: Instant::now(),
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.process_events();
        self.poll_oauth(ctx);
        if let Some(toast) = &self.toast {
            if toast.created.elapsed() > Duration::from_secs(6) {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        if self.screen == Screen::Unlocked {
            self.ensure_view_loaded();
            if let Some(form) = &self.add_account {
                if form.oauth_pending() {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
            }
            crate::ui::draw(self, ctx);
        } else {
            crate::ui::draw_auth(self, ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// Demo mode (MAILDESK_DEMO=1): seed a sample in-memory mailbox so the UI can
// be explored — or screenshotted for docs — without a real account. The demo
// account is in-memory only: it is never written to the vault and no network
// connection is made for it.
// ---------------------------------------------------------------------------

fn demo_mode_enabled() -> bool {
    match std::env::var("MAILDESK_DEMO") {
        Ok(value) => value == "1"
            || value.eq_ignore_ascii_case("true")
            || value.eq_ignore_ascii_case("on"),
        Err(_) => false,
    }
}

fn demo_account() -> Account {
    Account {
        id: "demo".to_string(),
        name: "Demo Mailbox".to_string(),
        email: "demo@maildesk.example".to_string(),
        provider: Provider::Google,
        imap_host: "imap.gmail.com".to_string(),
        imap_port: 993,
        imap_security: Security::Tls,
        smtp_host: "smtp.gmail.com".to_string(),
        smtp_port: 465,
        smtp_security: Security::Tls,
        username: "demo@maildesk.example".to_string(),
        auth: AuthMethod::Password {
            password: String::new(),
        },
        accept_invalid_certs: false,
        demo: true,
    }
}
