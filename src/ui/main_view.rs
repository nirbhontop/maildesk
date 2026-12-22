use crate::app::{AddAccountState, App, BodyState, ConfirmAction};
use crate::mail::worker::{MoveKind, WorkerCommand};
use crate::model::{Folder, FolderKind, MessageBody, MessageSummary, View};
use crate::theme::{self, ToastKind};
use crate::util;
use eframe::egui::{
    self, Align, Align2, Color32, Context, CursorIcon, FontFamily, FontId, Frame, Label, Layout,
    Margin, Response, RichText, ScrollArea, Sense, Spinner, Stroke, Ui,
};
use eframe::egui::Button;

pub fn draw(app: &mut App, ctx: &Context) {
    egui::SidePanel::left("maildesk-sidebar")
        .exact_width(272.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(theme::SIDEBAR_BG)
                .inner_margin(Margin::symmetric(12, 14)),
        )
        .show(ctx, |ui| sidebar(app, ui));

    egui::TopBottomPanel::top("maildesk-topbar")
        .exact_height(64.0)
        .frame(Frame::new().fill(theme::PANEL))
        .show(ctx, |ui| top_bar(app, ui));

    egui::SidePanel::left("maildesk-list")
        .resizable(true)
        .default_width(372.0)
        .width_range(300.0..=470.0)
        .frame(Frame::new().fill(theme::PANEL))
        .show(ctx, |ui| message_list(app, ui));

    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(theme::BG)
                .inner_margin(Margin::same(14)),
        )
        .show(ctx, |ui| reader(app, ui));
}

fn folder_icon(kind: FolderKind) -> &'static str {
    match kind {
        FolderKind::Inbox => "✉",
        FolderKind::Sent => "📤",
        FolderKind::Drafts => "📝",
        FolderKind::Archive => "📦",
        FolderKind::Spam => "⚠",
        FolderKind::Trash => "🗑",
        FolderKind::Other => "📁",
    }
}

fn sidebar_section(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(
            RichText::new(text)
                .family(theme::semibold_family())
                .size(9.5)
                .color(theme::SIDEBAR_FAINT),
        );
    });
    ui.add_space(1.0);
}

fn sidebar_note(ui: &mut Ui, text: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.add_space(40.0);
        ui.add(
            Label::new(RichText::new(text).size(11.0).color(color)).wrap(),
        );
    });
}

fn sidebar(app: &mut App, ui: &mut Ui) {
    ui.set_width(ui.available_width());

    ui.horizontal(|ui| {
        Frame::new()
            .fill(theme::SIDEBAR_SELECTED)
            .corner_radius(11)
            .inner_margin(Margin::symmetric(9, 6))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("✉")
                        .family(theme::semibold_family())
                        .size(19.0)
                        .color(theme::LIME),
                );
            });
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.label(theme::rich_semibold("Maildesk", 19.0, theme::SIDEBAR_TEXT));
            ui.label(
                RichText::new("LOCAL-FIRST MAIL")
                    .family(theme::medium_family())
                    .size(8.5)
                    .color(theme::SIDEBAR_FAINT),
            );
        });
    });

    ui.add_space(8.0);
    let compose_response = ui
        .add_sized(
            [ui.available_width(), 40.0],
            Button::new(
                RichText::new("📝   Compose")
                    .family(theme::semibold_family())
                    .size(14.0)
                    .color(theme::SIDEBAR_BG_DEEP),
            )
            .fill(theme::LIME)
            .stroke(Stroke::NONE)
            .corner_radius(10),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if compose_response.clicked() {
        app.open_new_compose();
    }

    ui.add_space(6.0);
    let scroll_height = (ui.available_height() - 90.0).max(120.0);
    ScrollArea::vertical()
        .id_salt("maildesk-sidebar-scroll")
        .auto_shrink([false, false])
        .max_height(scroll_height)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            sidebar_section(ui, "MAILBOXES");
            for kind in [
                FolderKind::Inbox,
                FolderKind::Sent,
                FolderKind::Drafts,
                FolderKind::Archive,
                FolderKind::Spam,
                FolderKind::Trash,
            ] {
                if kind == FolderKind::Inbox {
                    let selected = app.view == View::Unified(FolderKind::Inbox);
                    let unread = app.unified_unread(FolderKind::Inbox);
                    if theme::sidebar_item(
                        ui,
                        folder_icon(FolderKind::Inbox),
                        FolderKind::Inbox.unified_label(),
                        selected,
                        Some(unread),
                        0.0,
                        false,
                    )
                    .clicked()
                    {
                        app.open_view(View::Unified(FolderKind::Inbox));
                    }
                    let starred_selected = app.view == View::Starred(None);
                    let starred = app.starred_count();
                    if theme::sidebar_item(
                        ui,
                        "★",
                        "Starred",
                        starred_selected,
                        Some(starred),
                        0.0,
                        false,
                    )
                    .clicked()
                    {
                        app.open_view(View::Starred(None));
                    }
                } else {
                    let selected = app.view == View::Unified(kind);
                    let unread = app.unified_unread(kind);
                    if theme::sidebar_item(
                        ui,
                        folder_icon(kind),
                        kind.unified_label(),
                        selected,
                        Some(unread),
                        0.0,
                        false,
                    )
                    .clicked()
                    {
                        app.open_view(View::Unified(kind));
                    }
                }
            }

            sidebar_section(ui, "ACCOUNTS");
            if app.accounts.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("No accounts connected yet.")
                            .size(11.5)
                            .color(theme::SIDEBAR_FAINT),
                    );
                });
                ui.add_space(2.0);
            }

            let accounts = app.accounts.clone();
            for account in &accounts {
                let state = app.folder_states.get(&account.id);
                let loading = state.map(|s| s.loading).unwrap_or(false);
                let loaded = state.map(|s| s.loaded).unwrap_or(false);
                let error = state.and_then(|s| s.error.clone());
                let folders: Vec<Folder> = state.map(|s| s.folders.clone()).unwrap_or_default();
                let open = app.sidebar_open.get(&account.id).copied().unwrap_or(true);
                let selected = match &app.view {
                    View::Folder { account_id, .. } => account_id == &account.id,
                    View::Starred(Some(id)) => id == &account.id,
                    _ => false,
                };

                let (main, toggle) = theme::sidebar_account_header(
                    ui,
                    &account.email,
                    account.provider.initial(),
                    theme::provider_color(account.provider),
                    open,
                    selected,
                    error.is_some(),
                );
                if main.clicked() {
                    if let Some(folder) = folders
                        .iter()
                        .find(|f| f.kind == FolderKind::Inbox)
                        .or_else(|| folders.first())
                    {
                        app.open_view(View::Folder {
                            account_id: account.id.clone(),
                            folder: folder.name.clone(),
                        });
                    } else if let Some(err) = &error {
                        app.toast(
                            ToastKind::Error,
                            format!("Could not load {}: {err}", account.email),
                        );
                    } else {
                        app.toast(
                            ToastKind::Info,
                            format!("Folders are still loading for {}.", account.email),
                        );
                    }
                }
                if toggle.clicked() {
                    app.sidebar_open.insert(account.id.clone(), !open);
                }

                if open {
                    if error.is_some() && folders.is_empty() {
                        sidebar_note(ui, "Not synced — check Settings", Color32::from_rgb(232, 122, 101));
                    } else if loading && !loaded && folders.is_empty() {
                        sidebar_note(ui, "Loading folders…", theme::SIDEBAR_FAINT);
                    }
                    for kind in [
                        FolderKind::Inbox,
                        FolderKind::Sent,
                        FolderKind::Drafts,
                        FolderKind::Archive,
                        FolderKind::Spam,
                        FolderKind::Trash,
                    ] {
                        for folder in folders.iter().filter(|f| f.kind == kind) {
                            let selected_folder = app.view
                                == View::Folder {
                                    account_id: account.id.clone(),
                                    folder: folder.name.clone(),
                                };
                            if theme::sidebar_item(
                                ui,
                                folder_icon(folder.kind),
                                &folder.display_name,
                                selected_folder,
                                Some(folder.unread),
                                30.0,
                                true,
                            )
                            .clicked()
                            {
                                app.open_view(View::Folder {
                                    account_id: account.id.clone(),
                                    folder: folder.name.clone(),
                                });
                            }
                        }
                    }
                    for folder in folders.iter().filter(|f| f.kind == FolderKind::Other) {
                        let selected_folder = app.view
                            == View::Folder {
                                account_id: account.id.clone(),
                                folder: folder.name.clone(),
                            };
                        if theme::sidebar_item(
                            ui,
                            folder_icon(FolderKind::Other),
                            &folder.display_name,
                            selected_folder,
                            Some(folder.unread),
                            30.0,
                            true,
                        )
                        .clicked()
                        {
                            app.open_view(View::Folder {
                                account_id: account.id.clone(),
                                folder: folder.name.clone(),
                            });
                        }
                    }
                }
            }

            ui.add_space(8.0);
            if theme::soft_button(ui, "➕  Add another account").clicked() {
                app.add_account = Some(AddAccountState::new(&app.oauth_clients));
            }
        });

    ui.add_space(2.0);
    if theme::sidebar_item(
        ui,
        "⚙",
        "Settings & privacy",
        app.settings_open,
        None,
        0.0,
        false,
    )
    .clicked()
    {
        app.settings_open = true;
    }
    if theme::sidebar_item(ui, "🔒", "Lock vault", false, None, 0.0, false).clicked() {
        app.lock_vault();
    }
}

// ---------------------------------------------------------------------------
// Top bar
// ---------------------------------------------------------------------------

fn heading(app: &App) -> (String, String) {
    match &app.view {
        View::Unified(kind) => {
            let title = kind.unified_label().to_string();
            let count = app.unified_account_count();
            let unread = app.unified_unread(*kind);
            let accounts_label = format!("{} account{}", count, if count == 1 { "" } else { "s" });
            let sub = if count == 0 {
                "No accounts yet".to_string()
            } else if unread > 0 {
                format!("{unread} unread across {accounts_label}")
            } else if *kind == FolderKind::Inbox {
                format!("All caught up across {accounts_label}")
            } else {
                format!("Across {accounts_label}")
            };
            (title, sub)
        }
        View::Starred(filter) => {
            let sub = match filter {
                Some(account_id) => format!("Starred mail in {}", app.account_email(account_id)),
                None => "Flagged mail from loaded folders".to_string(),
            };
            ("Starred".to_string(), sub)
        }
        View::Folder {
            account_id,
            folder,
        } => {
            let title = app
                .folder_states
                .get(account_id)
                .and_then(|state| state.folders.iter().find(|f| &f.name == folder))
                .map(|f| f.display_name.clone())
                .unwrap_or_else(|| folder.clone());
            let email = app.account_email(account_id);
            (title, email)
        }
    }
}

fn search_box(ui: &mut Ui, search: &mut String) {
    ui.allocate_ui_with_layout(
        egui::vec2(236.0, 36.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            theme::input_frame(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🔍").size(13.0).color(theme::SUBTLE));
                    ui.add(
                        egui::TextEdit::singleline(search)
                            .frame(false)
                            .hint_text(RichText::new("Search loaded mail").color(theme::SUBTLE).size(13.0))
                            .desired_width(f32::INFINITY)
                            .font(FontId::new(13.5, FontFamily::Proportional)),
                    );
                    if !search.is_empty() {
                        let clear = ui.add(
                            Button::new(RichText::new("✕").size(11.5).color(theme::MUTED))
                                .frame(false)
                                .corner_radius(8),
                        );
                        if clear.clicked() {
                            search.clear();
                        }
                    }
                });
            });
        },
    );
}

fn top_bar(app: &mut App, ui: &mut Ui) {
    let rect = ui.max_rect();
    let (title, subtitle) = heading(app);
    Frame::new()
        .inner_margin(Margin::symmetric(20, 0))
        .show(ui, |ui| {
            ui.set_min_height(64.0);
            ui.set_width(ui.available_width());
            ui.horizontal_centered(|ui| {
                ui.vertical(|ui| {
                    ui.label(theme::rich_semibold(title, 19.0, theme::TEXT));
                    ui.label(RichText::new(subtitle).size(12.0).color(theme::MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.is_refreshing() {
                        ui.allocate_ui_with_layout(
                            egui::vec2(34.0, 34.0),
                            Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.add(Spinner::new().size(16.0).color(theme::ACCENT));
                            },
                        )
                        .response
                        .on_hover_text("Refreshing accounts…");
                    } else if theme::icon_button(ui, "⟳", "Refresh all accounts").clicked() {
                        app.refresh_all();
                    }
                    ui.add_space(4.0);
                    search_box(ui, &mut app.search);
                });
            });
        });
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 1.0),
            egui::pos2(rect.right(), rect.bottom() - 1.0),
        ],
        Stroke::new(1.0_f32, theme::BORDER),
    );
}

// ---------------------------------------------------------------------------
// Message list
// ---------------------------------------------------------------------------

fn empty_block(
    ui: &mut Ui,
    icon: &str,
    title: &str,
    text: &str,
    action: Option<&str>,
    top_fraction: f32,
) -> bool {
    let height = ui.available_height();
    let width = (ui.available_width() - 24.0).clamp(180.0, 360.0);
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space((height * top_fraction).max(28.0));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(58.0, 58.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 29.0, theme::ACCENT_SOFT);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icon,
            FontId::new(24.0, FontFamily::Proportional),
            theme::ACCENT,
        );
        ui.add_space(10.0);
        ui.label(theme::rich_semibold(title, 16.5, theme::TEXT));
        ui.add_space(2.0);
        ui.allocate_ui_with_layout(
            egui::vec2(width, 0.0),
            Layout::top_down(Align::Center),
            |ui| {
                ui.add(
                    Label::new(RichText::new(text).size(12.5).color(theme::MUTED)).wrap(),
                );
            },
        );
        if let Some(label) = action {
            ui.add_space(12.0);
            if theme::primary_button(ui, label).clicked() {
                clicked = true;
            }
        }
    });
    clicked
}

fn empty_block_inline(
    ui: &mut Ui,
    icon: &str,
    title: &str,
    text: &str,
    action: Option<&str>,
    top_fraction: f32,
) -> bool {
    Frame::new()
        .inner_margin(Margin::symmetric(18, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            empty_block(ui, icon, title, text, action, top_fraction)
        })
        .inner
}

fn ellipsize(painter: &egui::Painter, text: &str, font: FontId, max_width: f32) -> String {
    if max_width <= 12.0 {
        return String::new();
    }
    let full = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    if full.size().x <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high + 1) / 2;
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        let width = painter
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x;
        if width <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    if low == 0 {
        "…".to_string()
    } else {
        let mut out: String = chars[..low].iter().collect();
        out = out.trim_end().to_string();
        out.push('…');
        out
    }
}

fn message_row(
    ui: &mut Ui,
    msg: &MessageSummary,
    account_email: &str,
    selected: bool,
) -> (bool, bool) {
    let width = ui.available_width();
    let (rect, row_response) = ui.allocate_exact_size(egui::vec2(width, 92.0), Sense::click());
    let row_response = row_response.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = row_response.hovered();

    let star_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 24.0, rect.top() + 64.0),
        egui::vec2(28.0, 28.0),
    );
    let star_response = ui
        .interact(
            star_rect,
            ui.id().with(("list-star", &msg.key)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if msg.flagged { "Unstar" } else { "Star" });

    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 0.0, theme::SELECTED_ROW);
        painter.rect_filled(
            egui::Rect::from_min_max(
                rect.min,
                egui::pos2(rect.left() + 3.0, rect.max.y),
            ),
            0.0,
            theme::ACCENT,
        );
    } else if hovered {
        painter.rect_filled(rect, 0.0, theme::HOVER);
    }
    painter.line_segment(
        [
            egui::pos2(rect.left() + 14.0, rect.bottom()),
            egui::pos2(rect.right() - 14.0, rect.bottom()),
        ],
        Stroke::new(1.0_f32, theme::BORDER_SOFT),
    );

    if !msg.seen {
        painter.circle_filled(
            egui::pos2(rect.left() + 11.0, rect.top() + 32.0),
            3.5,
            theme::ACCENT,
        );
    }

    let avatar_center = egui::pos2(rect.left() + 43.0, rect.top() + 36.0);
    let sender_color = theme::sender_color(&msg.from_email);
    painter.circle_filled(avatar_center, 17.0, theme::tint(sender_color, 38));
    painter.text(
        avatar_center,
        Align2::CENTER_CENTER,
        util::initials(&msg.from_name, &msg.from_email),
        FontId::new(11.5, theme::semibold_family()),
        sender_color,
    );

    let text_x = rect.left() + 69.0;
    let right = rect.right() - 14.0;

    let date_text = util::format_list_date(msg.date_ts);
    let date_color = if msg.seen { theme::SUBTLE } else { theme::ACCENT };
    let date_galley = painter.layout_no_wrap(
        date_text,
        FontId::new(11.0, theme::medium_family()),
        date_color,
    );
    let date_width = date_galley.size().x;
    painter.galley(
        egui::pos2(right - date_width, rect.top() + 19.0 - date_galley.size().y / 2.0),
        date_galley,
        date_color,
    );

    let sender_font = FontId::new(
        13.5,
        if msg.seen {
            theme::medium_family()
        } else {
            theme::semibold_family()
        },
    );
    let sender_color_text = if msg.seen { theme::TEXT_SOFT } else { theme::TEXT };
    let sender_text = ellipsize(
        painter,
        &msg.participant_label(),
        sender_font.clone(),
        (right - text_x - date_width - 10.0).max(20.0),
    );
    painter.text(
        egui::pos2(text_x, rect.top() + 19.0),
        Align2::LEFT_CENTER,
        sender_text,
        sender_font,
        sender_color_text,
    );

    let subject_font = FontId::new(
        13.0,
        if msg.seen {
            FontFamily::Proportional
        } else {
            theme::semibold_family()
        },
    );
    let subject_raw = if msg.subject.trim().is_empty() {
        "(no subject)"
    } else {
        msg.subject.trim()
    };
    let subject_text = ellipsize(
        painter,
        subject_raw,
        subject_font.clone(),
        right - text_x,
    );
    painter.text(
        egui::pos2(text_x, rect.top() + 42.0),
        Align2::LEFT_CENTER,
        subject_text,
        subject_font,
        if msg.seen { theme::TEXT_SOFT } else { theme::TEXT },
    );

    let third_text = ellipsize(
        painter,
        &format!("via {account_email}"),
        FontId::new(11.5, FontFamily::Proportional),
        (right - text_x - 30.0).max(20.0),
    );
    painter.text(
        egui::pos2(text_x, rect.top() + 64.0),
        Align2::LEFT_CENTER,
        third_text,
        FontId::new(11.5, FontFamily::Proportional),
        theme::SUBTLE,
    );

    let star_glyph = if msg.flagged { "★" } else { "☆" };
    let star_color = if msg.flagged {
        theme::STAR
    } else if star_response.hovered() || selected {
        theme::STAR
    } else {
        theme::SUBTLE
    };
    painter.text(
        star_rect.center(),
        Align2::CENTER_CENTER,
        star_glyph,
        FontId::new(17.0, FontFamily::Proportional),
        star_color,
    );

    (row_response.clicked() && !star_response.clicked(), star_response.clicked())
}

fn retry_errored_targets(app: &mut App) {
    let targets = app.view_targets();
    for (account_id, folder) in targets {
        let has_error = app
            .caches
            .get(&(account_id.clone(), folder.clone()))
            .map(|cache| cache.error.is_some())
            .unwrap_or(false);
        if has_error {
            app.reload_folder(&account_id, &folder);
        }
    }
}

fn message_list(app: &mut App, ui: &mut Ui) {
    ui.set_width(ui.available_width());

    if app.accounts.is_empty() {
        if empty_block_inline(
            ui,
            "✉",
            "Connect your first mailbox",
            "Add a Gmail, Outlook, Proton or other IMAP account. Your sign-ins stay encrypted on this PC, and there is no Maildesk server in between.",
            Some("Add account"),
            0.18,
        ) {
            app.add_account = Some(AddAccountState::new(&app.oauth_clients));
        }
        return;
    }

    let messages = app.filtered_messages();
    let targets = app.view_targets();
    let total_in_view = app.messages_for_view().len();
    let searching = !app.search.trim().is_empty();

    if messages.is_empty() {
        if searching && total_in_view > 0 {
            if empty_block_inline(
                ui,
                "🔍",
                "No matches",
                "No loaded message matches your search. Try a different word, or clear the search to see everything again.",
                Some("Clear search"),
                0.18,
            ) {
                app.search.clear();
            }
            return;
        }

        if targets.is_empty() {
            let any_loading = app.folder_states.values().any(|s| s.loading)
                || app.pending_refresh.iter().any(|id| app.account(id).is_some());
            let any_account_error = app
                .accounts
                .iter()
                .find_map(|a| app.folder_states.get(&a.id).and_then(|s| s.error.clone()));
            if let Some(err) = any_account_error {
                if empty_block_inline(
                    ui,
                    "⚠",
                    "Could not load mail",
                    &err,
                    Some("Retry all accounts"),
                    0.16,
                ) {
                    for account in app.accounts.clone() {
                        if !app.workers.contains_key(&account.id) {
                            continue;
                        }
                        app.pending_refresh.insert(account.id.clone());
                        app.send_to(&account.id, WorkerCommand::RefreshAll);
                    }
                }
                return;
            }
            if any_loading {
                loading_block(ui, "Loading folders…");
                return;
            }
            let (title, text) = match &app.view {
                View::Starred(_) => (
                    "No starred messages yet",
                    "Star important messages and they will show up here, across all your accounts.",
                ),
                View::Unified(FolderKind::Spam) => (
                    "No Spam folders",
                    "None of your connected accounts has a Spam or Junk folder.",
                ),
                View::Unified(FolderKind::Trash) => (
                    "No Trash folders",
                    "None of your connected accounts has a Trash folder.",
                ),
                View::Unified(FolderKind::Archive) => (
                    "No Archive folders",
                    "None of your connected accounts has an Archive folder.",
                ),
                View::Unified(FolderKind::Sent) => (
                    "No Sent folders",
                    "None of your connected accounts has a Sent folder.",
                ),
                View::Unified(FolderKind::Drafts) => (
                    "No Drafts folders",
                    "None of your connected accounts has a Drafts folder.",
                ),
                View::Unified(FolderKind::Inbox) => (
                    "No Inbox folders",
                    "None of your connected accounts has an Inbox folder.",
                ),
                _ => ("Nothing here yet", "This folder has no messages."),
            };
            empty_block_inline(ui, "✉", title, text, None, 0.18);
            return;
        }

        if let Some((account_id, error)) = app.view_error() {
            let account = app.account_email(&account_id);
            let message = format!("{account}: {error}");
            if empty_block_inline(
                ui,
                "⚠",
                "Could not load this folder",
                &message,
                Some("Retry"),
                0.16,
            ) {
                retry_errored_targets(app);
            }
            return;
        }

        if app.view_loading()
            || targets.iter().any(|(account_id, folder)| {
                app.caches
                    .get(&(account_id.clone(), folder.clone()))
                    .map(|cache| cache.loading)
                    .unwrap_or(true)
            })
        {
            loading_block(ui, "Loading messages…");
            return;
        }

        let (title, text) = match &app.view {
            View::Unified(FolderKind::Spam) => (
                "Spam is empty",
                "Messages that your providers mark as spam will appear here.",
            ),
            View::Unified(FolderKind::Trash) => (
                "Trash is empty",
                "Deleted messages stay here until you remove them for good.",
            ),
            View::Unified(FolderKind::Sent) => (
                "No sent mail yet",
                "Messages you send from Maildesk will be saved here.",
            ),
            View::Unified(FolderKind::Drafts) => (
                "No drafts",
                "Drafts you save from the compose window will appear here.",
            ),
            View::Unified(FolderKind::Archive) => (
                "Nothing archived yet",
                "Archive messages to clear them out of the inbox without deleting them.",
            ),
            View::Unified(FolderKind::Inbox) => (
                "Inbox is empty",
                "You are all caught up. New mail will show up here.",
            ),
            _ => (
                "This folder is empty",
                "There are no messages here right now."
            ),
        };
        empty_block_inline(ui, "✉", title, text, None, 0.18);
        return;
    }

    let has_more = app.view_has_more();
    let loading_more = app.view_loading_more();
    let filtered_count = messages.len();

    ScrollArea::vertical()
        .id_salt(("maildesk-message-list", &app.view))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for msg in &messages {
                let account_email = app
                    .account(&msg.key.account_id)
                    .map(|a| a.email.clone())
                    .unwrap_or_default();
                let selected = app.selected.as_ref() == Some(&msg.key);
                let (row_clicked, star_clicked) =
                    message_row(ui, msg, &account_email, selected);
                if star_clicked {
                    app.toggle_star(&msg.key, !msg.flagged);
                } else if row_clicked {
                    app.select_message(msg.key.clone());
                }
            }
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                if has_more {
                    if loading_more {
                        ui.horizontal(|ui| {
                            ui.add(Spinner::new().size(14.0).color(theme::ACCENT));
                            ui.label(
                                RichText::new("Loading more…")
                                    .size(12.0)
                                    .color(theme::MUTED),
                            );
                        });
                    } else if theme::secondary_button(ui, "Load more messages").clicked() {
                        app.load_more_view();
                    }
                } else if searching {
                    ui.label(
                        RichText::new(format!("{filtered_count} matching message(s)"))
                            .size(11.5)
                            .color(theme::SUBTLE),
                    );
                } else {
                    ui.label(
                        RichText::new(format!("{filtered_count} message(s) loaded"))
                            .size(11.5)
                            .color(theme::SUBTLE),
                    );
                }
            });
            ui.add_space(14.0);
        });
}

fn loading_block(ui: &mut Ui, text: &str) {
    let height = ui.available_height();
    ui.vertical_centered(|ui| {
        ui.add_space((height * 0.24).max(40.0));
        ui.add(Spinner::new().size(22.0).color(theme::ACCENT));
        ui.add_space(6.0);
        ui.label(RichText::new(text).size(12.5).color(theme::MUTED));
    });
}

// ---------------------------------------------------------------------------
// Reader pane
// ---------------------------------------------------------------------------

enum LoadedSlot {
    Loading,
    Loaded(MessageBody),
    Error(String),
}

fn soft_danger_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(
            RichText::new(text)
                .family(theme::medium_family())
                .size(13.5)
                .color(theme::DANGER),
        )
        .fill(theme::DANGER_SOFT)
        .stroke(Stroke::NONE)
        .corner_radius(10)
        .min_size(egui::vec2(0.0, 36.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn move_kind_for(kind: FolderKind) -> Option<MoveKind> {
    match kind {
        FolderKind::Inbox => Some(MoveKind::Inbox),
        FolderKind::Archive => Some(MoveKind::Archive),
        FolderKind::Spam => Some(MoveKind::Spam),
        FolderKind::Trash => Some(MoveKind::Trash),
        _ => None,
    }
}

fn banner(ui: &mut Ui, icon: &str, text: &str, fill: Color32, color: Color32) {
    Frame::new()
        .fill(fill)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::rich_bold(icon, 13.0, color));
                ui.add(Label::new(RichText::new(text).size(12.5).color(color)).wrap());
            });
        });
}

fn reader(app: &mut App, ui: &mut Ui) {
    let panel_height = ui.available_height();
    Frame::new()
        .fill(theme::PANEL)
        .corner_radius(16)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(panel_height);

            let Some(key) = app.selected.clone() else {
                empty_block(
                    ui,
                    "✉",
                    "Select a message to read",
                    "Choose a message from the list. Maildesk converts HTML to safe text and never loads remote images or tracking pixels.",
                    None,
                    0.26,
                );
                return;
            };

            let Some(summary) = app.find_summary(&key) else {
                empty_block(
                    ui,
                    "✉",
                    "This message is not here anymore",
                    "It may have been moved or deleted. Pick another message from the list.",
                    None,
                    0.26,
                );
                return;
            };

            let slot = match app.bodies.get(&key) {
                Some(BodyState::Loaded(body)) => LoadedSlot::Loaded(body.clone()),
                Some(BodyState::Error(error)) => LoadedSlot::Error(error.clone()),
                _ => LoadedSlot::Loading,
            };
            let body_loaded = matches!(slot, LoadedSlot::Loaded(_));
            let folders: Vec<Folder> = app
                .folder_states
                .get(&key.account_id)
                .map(|state| state.folders.clone())
                .unwrap_or_default();

            // Toolbar
            Frame::new()
                .inner_margin(Margin::symmetric(18, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        ui.add_enabled_ui(body_loaded, |ui| {
                            if theme::secondary_button(ui, "Reply").clicked() {
                                app.start_reply(false);
                            }
                            if theme::secondary_button(ui, "Reply all").clicked() {
                                app.start_reply(true);
                            }
                            if theme::secondary_button(ui, "Forward").clicked() {
                                app.start_forward();
                            }
                        });
                        if theme::secondary_button(
                            ui,
                            if summary.flagged { "★ Starred" } else { "☆ Star" },
                        )
                        .clicked()
                        {
                            app.toggle_star(&key, !summary.flagged);
                        }
                        if theme::secondary_button(ui, "Mark unread").clicked() {
                            app.mark_unread(&key);
                        }
                        ui.menu_button(
                            RichText::new("Move to…")
                                .family(theme::medium_family())
                                .size(13.5)
                                .color(theme::TEXT_SOFT),
                            |ui| {
                                ui.set_min_width(220.0);
                                ui.label(
                                    RichText::new("Move to")
                                        .family(theme::semibold_family())
                                        .size(11.5)
                                        .color(theme::MUTED),
                                );
                                for kind in [
                                    FolderKind::Inbox,
                                    FolderKind::Archive,
                                    FolderKind::Spam,
                                    FolderKind::Trash,
                                ] {
                                    if kind == summary.folder_kind {
                                        continue;
                                    }
                                    let Some(move_kind) = move_kind_for(kind) else {
                                        continue;
                                    };
                                    if ui
                                        .button(format!("{}   {}", folder_icon(kind), kind.label()))
                                        .clicked()
                                    {
                                        app.move_message(&key, move_kind);
                                        ui.close();
                                    }
                                }
                                if !folders.is_empty() {
                                    ui.separator();
                                    ui.label(
                                        RichText::new("FOLDERS")
                                            .family(theme::semibold_family())
                                            .size(10.0)
                                            .color(theme::MUTED),
                                    );
                                    ScrollArea::vertical()
                                        .max_height(240.0)
                                        .show(ui, |ui| {
                                            for folder in &folders {
                                                if folder.name == key.folder {
                                                    continue;
                                                }
                                                if ui
                                                    .button(util::truncate_chars(
                                                        &folder.display_name,
                                                        34,
                                                    ))
                                                    .clicked()
                                                {
                                                    app.move_message_to_folder(
                                                        &key,
                                                        &folder.name,
                                                    );
                                                    ui.close();
                                                }
                                            }
                                        });
                                }
                            },
                        );
                        if summary.folder_kind == FolderKind::Spam
                            && theme::secondary_button(ui, "Not spam").clicked()
                        {
                            app.move_message(&key, MoveKind::Inbox);
                        }
                        if summary.folder_kind == FolderKind::Trash {
                            if soft_danger_button(ui, "Delete forever").clicked() {
                                app.confirm = Some(ConfirmAction::DeleteForever(key.clone()));
                            }
                        } else if theme::secondary_button(ui, "🗑 Trash")
                            .on_hover_text("Move this message to Trash")
                            .clicked()
                        {
                            app.move_message(&key, MoveKind::Trash);
                        }
                    });
                });
            theme::divider(ui);

            let loaded: Option<&MessageBody> = match &slot {
                LoadedSlot::Loaded(body) => Some(body),
                _ => None,
            };
            let subject = loaded
                .map(|b| b.subject.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| summary.subject.trim().to_string());
            let subject = if subject.is_empty() {
                "(no subject)".to_string()
            } else {
                subject
            };
            let from_name = loaded
                .map(|b| b.from_name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| summary.from_name.clone());
            let from_email = loaded
                .map(|b| b.from_email.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| summary.from_email.clone());
            let date_ts = loaded
                .map(|b| b.date_ts)
                .filter(|ts| *ts > 0)
                .unwrap_or(summary.date_ts);
            let sender_color = theme::sender_color(&from_email);
            let sender_display = if from_name.trim().is_empty() {
                if from_email.trim().is_empty() {
                    "(unknown sender)".to_string()
                } else {
                    from_email.clone()
                }
            } else {
                from_name.clone()
            };

            let scroll_height = (ui.available_height() - 2.0).max(120.0);
            ScrollArea::vertical()
                .id_salt(("maildesk-reader", &key))
                .auto_shrink([false, false])
                .max_height(scroll_height)
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(22, 18))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());

                            if summary.folder_kind == FolderKind::Spam {
                                banner(
                                    ui,
                                    "⚠",
                                    "This message is in Spam. Be careful with links, attachments and requests for personal details.",
                                    theme::WARNING_SOFT,
                                    theme::WARNING,
                                );
                                ui.add_space(10.0);
                            } else if summary.folder_kind == FolderKind::Trash {
                                banner(
                                    ui,
                                    "🗑",
                                    "This message is in Trash. Move it to Inbox to keep it, or delete it forever.",
                                    theme::PANEL_ALT,
                                    theme::TEXT_SOFT,
                                );
                                ui.add_space(10.0);
                            }

                            ui.add(
                                Label::new(theme::rich_semibold(subject, 21.0, theme::TEXT))
                                    .wrap(),
                            );
                            ui.add_space(10.0);

                            ui.horizontal(|ui| {
                                theme::avatar(
                                    ui,
                                    &util::initials(&from_name, &from_email),
                                    sender_color,
                                    40.0,
                                    true,
                                );
                                ui.add_space(2.0);
                                ui.vertical(|ui| {
                                    ui.label(theme::rich_medium(sender_display, 14.5, theme::TEXT));
                                    if !from_email.trim().is_empty() {
                                        ui.label(
                                            RichText::new(&from_email)
                                                .size(12.0)
                                                .color(theme::MUTED),
                                        );
                                    }
                                });
                                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                    ui.label(
                                        RichText::new(util::format_full_date(date_ts))
                                            .size(11.5)
                                            .color(theme::MUTED),
                                    );
                                });
                            });

                            if let Some(body) = loaded {
                                ui.add_space(6.0);
                                if !body.to.is_empty() {
                                    ui.horizontal(|ui| {
                                        ui.label(theme::rich_medium("To", 12.0, theme::MUTED));
                                        ui.add(
                                            Label::new(
                                                RichText::new(body.to.join(", "))
                                                    .size(12.0)
                                                    .color(theme::TEXT_SOFT),
                                            )
                                            .wrap(),
                                        );
                                    });
                                }
                                if !body.cc.is_empty() {
                                    ui.horizontal(|ui| {
                                        ui.label(theme::rich_medium("Cc", 12.0, theme::MUTED));
                                        ui.add(
                                            Label::new(
                                                RichText::new(body.cc.join(", "))
                                                    .size(12.0)
                                                    .color(theme::TEXT_SOFT),
                                            )
                                            .wrap(),
                                        );
                                    });
                                }
                            }

                            ui.add_space(10.0);
                            theme::divider(ui);
                            ui.add_space(12.0);

                            match &slot {
                                LoadedSlot::Loading => {
                                    ui.horizontal(|ui| {
                                        ui.add(Spinner::new().size(18.0).color(theme::ACCENT));
                                        ui.label(
                                            RichText::new("Loading message…")
                                                .size(13.0)
                                                .color(theme::MUTED),
                                        );
                                    });
                                }
                                LoadedSlot::Error(error) => {
                                    banner(
                                        ui,
                                        "!",
                                        &format!("Could not load this message: {error}"),
                                        theme::DANGER_SOFT,
                                        theme::DANGER,
                                    );
                                    ui.add_space(8.0);
                                    if theme::secondary_button(ui, "Retry").clicked() {
                                        app.bodies.insert(key.clone(), BodyState::Loading);
                                        app.send_to(
                                            &key.account_id,
                                            WorkerCommand::LoadBody { key: key.clone() },
                                        );
                                    }
                                }
                                LoadedSlot::Loaded(body) => {
                                    if !body.attachments.is_empty() {
                                        ui.horizontal_wrapped(|ui| {
                                            for attachment in &body.attachments {
                                                Frame::new()
                                                    .fill(theme::PANEL_ALT)
                                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                                    .corner_radius(10)
                                                    .inner_margin(Margin::symmetric(10, 8))
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new("📎")
                                                                    .size(14.0)
                                                                    .color(theme::TEXT_SOFT),
                                                            );
                                                            ui.vertical(|ui| {
                                                                ui.label(theme::rich_medium(
                                                                    util::truncate_chars(
                                                                        &attachment.name,
                                                                        30,
                                                                    ),
                                                                    12.5,
                                                                    theme::TEXT,
                                                                ));
                                                                ui.label(
                                                                    RichText::new(
                                                                        util::format_size(
                                                                            attachment.size,
                                                                        ),
                                                                    )
                                                                    .size(11.0)
                                                                    .color(theme::MUTED),
                                                                );
                                                            });
                                                            if theme::soft_button(ui, "Save")
                                                                .clicked()
                                                            {
                                                                let safe_name = std::path::Path::new(
                                                                    &attachment.name,
                                                                )
                                                                .file_name()
                                                                .and_then(|s| s.to_str())
                                                                .filter(|s| !s.is_empty())
                                                                .unwrap_or("attachment");
                                                                if let Some(path) =
                                                                    rfd::FileDialog::new()
                                                                        .set_file_name(safe_name)
                                                                        .save_file()
                                                                {
                                                                    match std::fs::write(
                                                                        &path,
                                                                        &attachment.data,
                                                                    ) {
                                                                        Ok(()) => app.toast(
                                                                            ToastKind::Success,
                                                                            format!(
                                                                                "Saved attachment to {}",
                                                                                path.display()
                                                                            ),
                                                                        ),
                                                                        Err(error) => app.toast(
                                                                            ToastKind::Error,
                                                                            format!(
                                                                                "Could not save the attachment: {error}"
                                                                            ),
                                                                        ),
                                                                    }
                                                                }
                                                            }
                                                        });
                                                    });
                                            }
                                        });
                                        ui.add_space(10.0);
                                    }

                                    if body.html_only || body.remote_content_blocked {
                                        Frame::new()
                                            .fill(theme::PANEL_ALT)
                                            .corner_radius(9)
                                            .inner_margin(Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new("🔒")
                                                            .size(12.5)
                                                            .color(theme::ACCENT),
                                                    );
                                                    ui.add(
                                                        Label::new(
                                                            RichText::new(
                                                                "HTML mail was converted to safe text on this device. Remote images and tracking pixels were not loaded.",
                                                            )
                                                            .size(11.5)
                                                            .color(theme::MUTED),
                                                        )
                                                        .wrap(),
                                                    );
                                                });
                                            });
                                        ui.add_space(10.0);
                                    }

                                    if body.text.trim().is_empty() {
                                        ui.label(
                                            RichText::new("This message has no text content.")
                                                .italics()
                                                .size(13.5)
                                                .color(theme::MUTED),
                                        );
                                    } else {
                                        ui.add(
                                            Label::new(
                                                RichText::new(&body.text)
                                                    .size(14.5)
                                                    .color(theme::TEXT),
                                            )
                                            .wrap(),
                                        );
                                    }

                                    if !body.links.is_empty() {
                                        ui.add_space(14.0);
                                        theme::divider(ui);
                                        ui.add_space(10.0);
                                        ui.label(theme::rich_semibold(
                                            "Links in this message",
                                            12.5,
                                            theme::TEXT_SOFT,
                                        ));
                                        ui.add_space(2.0);
                                        for link in body.links.iter().take(12) {
                                            let response = ui
                                                .link(
                                                    RichText::new(format!(
                                                        "{}",
                                                        util::truncate_chars(link, 88)
                                                    ))
                                                    .size(12.5),
                                                )
                                                .on_hover_text(link);
                                            if response.clicked() {
                                                if let Err(error) = webbrowser::open(link) {
                                                    app.toast(
                                                        ToastKind::Error,
                                                        format!(
                                                            "Could not open the link in your browser: {error}"
                                                        ),
                                                    );
                                                }
                                            }
                                        }
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(
                                                "Links open in your default browser. Check them before you sign in anywhere.",
                                            )
                                            .size(11.0)
                                            .color(theme::SUBTLE),
                                        );
                                    }

                                }
                            }
                        });
                });
        });
}

