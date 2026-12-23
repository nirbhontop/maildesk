use crate::app::App;
use crate::theme;
use eframe::egui::{
    self, Align, Button, Context, CursorIcon, Frame, Key, Label, Layout, Margin, RichText,
    ScrollArea, Spinner, Stroke, Ui,
};

fn error_box(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(theme::DANGER_SOFT)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::rich_bold("!", 14.0, theme::DANGER));
                ui.add(Label::new(RichText::new(text).size(13.0).color(theme::DANGER)).wrap());
            });
        });
}

fn compose_row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(52.0, 36.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new(label)
                        .family(theme::medium_family())
                        .size(12.5)
                        .color(theme::MUTED),
                );
            },
        );
        let width = (ui.available_width() - 4.0).max(120.0);
        ui.allocate_ui_with_layout(
            egui::vec2(width, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(width);
                add(ui);
            },
        );
    });
}

fn toggle_link(ui: &mut Ui, text: &str, active: bool) -> egui::Response {
    ui.add(
        Button::new(
            RichText::new(text)
                .family(theme::medium_family())
                .size(12.5)
                .color(if active { theme::ACCENT } else { theme::MUTED }),
        )
        .frame(false)
        .corner_radius(6),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn draw_compose(app: &mut App, ctx: &Context) {
    let Some(mut compose) = app.compose.take() else {
        return;
    };
    let accounts = app.accounts.clone();
    let max_height = (ctx.screen_rect().height() - 64.0).max(420.0);
    let busy = compose.is_busy();

    let subject_lower = compose.subject.trim().to_ascii_lowercase();
    let title = if compose.in_reply_to.is_some() {
        "Reply"
    } else if subject_lower.starts_with("fwd:") || subject_lower.starts_with("fw:") {
        "Forward"
    } else {
        "New message"
    };

    let selected_account_text = accounts
        .iter()
        .find(|a| a.id == compose.account_id)
        .map(|a| format!("{}  ·  {}", a.name, a.email))
        .unwrap_or_else(|| "Choose a sending account".to_string());

    let mut close = false;
    let mut send = false;
    let mut save = false;
    let mut attach = false;

    let modal_id = egui::Id::new("maildesk-compose");
    let modal_height = (ctx.screen_rect().height() - 48.0).max(420.0);
    egui::Modal::new(modal_id)
        .area(
            egui::Modal::default_area(modal_id)
                .default_size(egui::vec2(768.0, modal_height)),
        )
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ScrollArea::vertical()
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(720.0);

                    ui.horizontal(|ui| {
                        ui.label(theme::rich_semibold(title, 21.0, theme::TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(!busy, |ui| {
                                if theme::icon_button(ui, "×", "Close").clicked() {
                                    close = true;
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);

                    ui.add_enabled_ui(!busy, |ui| {
                        compose_row(ui, "From", |ui| {
                            egui::ComboBox::from_id_salt("compose-from")
                                .width(ui.available_width())
                                .selected_text(
                                    RichText::new(if accounts.is_empty() {
                                        "No accounts connected".to_string()
                                    } else {
                                        selected_account_text.clone()
                                    })
                                    .size(13.5),
                                )
                                .show_ui(ui, |ui| {
                                    for account in &accounts {
                                        ui.selectable_value(
                                            &mut compose.account_id,
                                            account.id.clone(),
                                            format!("{}  ·  {}  <{}>", account.name, account.email, account.email),
                                        );
                                    }
                                });
                        });

                        compose_row(ui, "To", |ui| {
                            let response = theme::text_input(
                                ui,
                                &mut compose.to,
                                "name@example.com, another@example.com",
                            );
                            if compose.focus_to {
                                response.request_focus();
                                compose.focus_to = false;
                            }
                        });

                        ui.horizontal(|ui| {
                            ui.add_space(60.0);
                            if toggle_link(ui, "Cc", compose.show_cc)
                                .on_hover_text(if compose.show_cc { "Hide Cc" } else { "Add Cc" })
                                .clicked()
                            {
                                compose.show_cc = !compose.show_cc;
                            }
                            if toggle_link(ui, "Bcc", compose.show_bcc)
                                .on_hover_text(if compose.show_bcc { "Hide Bcc" } else { "Add Bcc" })
                                .clicked()
                            {
                                compose.show_bcc = !compose.show_bcc;
                            }
                        });

                        if compose.show_cc {
                            compose_row(ui, "Cc", |ui| {
                                theme::text_input(ui, &mut compose.cc, "name@example.com");
                            });
                        }
                        if compose.show_bcc {
                            compose_row(ui, "Bcc", |ui| {
                                theme::text_input(
                                    ui,
                                    &mut compose.bcc,
                                    "Hidden from other recipients",
                                );
                            });
                        }

                        compose_row(ui, "Subject", |ui| {
                            theme::text_input(ui, &mut compose.subject, "Subject");
                        });

                        if !compose.attachments.is_empty() {
                            ui.add_space(4.0);
                            compose_row(ui, "Files", |ui| {
                                let mut remove_index: Option<usize> = None;
                                ui.horizontal_wrapped(|ui| {
                                    for (index, path) in compose.attachments.iter().enumerate() {
                                        Frame::new()
                                            .fill(theme::PANEL_ALT)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(9)
                                            .inner_margin(Margin::symmetric(8, 5))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new("📎")
                                                            .size(12.5)
                                                            .color(theme::TEXT_SOFT),
                                                    );
                                                    let name = path
                                                        .file_name()
                                                        .and_then(|s| s.to_str())
                                                        .unwrap_or("file");
                                                    ui.label(theme::rich_medium(
                                                        crate::util::truncate_chars(name, 28),
                                                        12.0,
                                                        theme::TEXT,
                                                    ));
                                                    if ui
                                                        .add(
                                                            Button::new(
                                                                RichText::new("×")
                                                                    .size(11.0)
                                                                    .color(theme::MUTED),
                                                            )
                                                            .frame(false)
                                                            .corner_radius(6),
                                                        )
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .on_hover_text("Remove attachment")
                                                        .clicked()
                                                    {
                                                        remove_index = Some(index);
                                                    }
                                                });
                                            });
                                    }
                                });
                                if let Some(index) = remove_index {
                                    compose.attachments.remove(index);
                                }
                            });
                        }

                        ui.add_space(4.0);
                        theme::multiline_input(
                            ui,
                            &mut compose.body,
                            "Write your message…",
                            13,
                        );

                        if let Some(error) = &compose.error {
                            ui.add_space(6.0);
                            error_box(ui, error);
                        }
                    });

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            if theme::secondary_button(ui, "📎  Attach files").clicked() {
                                attach = true;
                            }
                        });
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("Ctrl+Enter sends")
                                .size(11.0)
                                .color(theme::SUBTLE),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(!busy, |ui| {
                                let send_label = if compose.sending {
                                    "Sending…"
                                } else {
                                    "Send"
                                };
                                if theme::primary_button(ui, send_label).clicked() {
                                    send = true;
                                }
                                let draft_label = if compose.saving_draft {
                                    "Saving…"
                                } else {
                                    "Save draft"
                                };
                                if theme::secondary_button(ui, draft_label)
                                    .on_hover_text("Save a copy to this account's Drafts folder")
                                    .clicked()
                                {
                                    save = true;
                                }
                            });
                            if busy {
                                ui.add(Spinner::new().size(15.0).color(theme::ACCENT));
                            }
                        });
                    });

                    if !busy && ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter)) {
                        send = true;
                    }
                });
        });

    if attach && !compose.is_busy() {
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Attach files")
            .pick_files()
        {
            for path in paths {
                if !compose.attachments.contains(&path) {
                    compose.attachments.push(path);
                }
            }
        }
    }

    app.compose = Some(compose);
    if close {
        app.close_compose_requested();
        return;
    }
    if send {
        app.send_compose();
        return;
    }
    if save {
        app.save_draft();
    }
}
