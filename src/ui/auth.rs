use crate::app::{AddAccountState, AddMethod, App, ConfirmAction, Screen};
use crate::mail::worker::WorkerCommand;
use crate::model::{Provider, Security};
use crate::theme::{self, ToastKind};
use eframe::egui::{
    self, Align, Align2, Color32, Context, CursorIcon, FontId, Frame, Key, Label, Layout, Margin,
    RichText, ScrollArea, Sense, Spinner, Stroke, StrokeKind, Ui,
};

fn error_box(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(theme::DANGER_SOFT)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::rich_bold("!", 14.0, theme::DANGER));
                ui.add(
                    Label::new(RichText::new(text).size(13.0).color(theme::DANGER)).wrap(),
                );
            });
        });
}

fn note_box(ui: &mut Ui, icon: &str, text: &str, fill: Color32, text_color: Color32) {
    Frame::new()
        .fill(fill)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::rich_bold(icon, 13.0, text_color));
                ui.add(Label::new(RichText::new(text).size(12.5).color(text_color)).wrap());
            });
        });
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .family(theme::medium_family())
            .size(12.5)
            .color(theme::TEXT_SOFT),
    );
}

fn brand_mark(ui: &mut Ui, size: f32) {
    Frame::new()
        .fill(theme::SIDEBAR_BG)
        .corner_radius((size * 0.28) as u8)
        .inner_margin(Margin::symmetric((size * 0.24) as i8, (size * 0.17) as i8))
        .show(ui, |ui| {
            ui.label(
                RichText::new("✉")
                    .size(size * 0.52)
                    .color(theme::LIME)
                    .family(theme::semibold_family()),
            );
        });
}

// ---------------------------------------------------------------------------
// First run and unlock screens
// ---------------------------------------------------------------------------

pub fn draw_auth_screen(app: &mut App, ctx: &Context) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(theme::BG))
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            // Modern background accents
            ui.painter().circle_filled(
                egui::pos2(rect.left() + 120.0, rect.bottom() - 20.0),
                300.0,
                theme::tint(theme::ACCENT, 10),
            );
            ui.painter().circle_filled(
                egui::pos2(rect.right() - 40.0, rect.top() + 40.0),
                200.0,
                theme::tint(theme::LIME, 40),
            );

            let first_run = app.screen == Screen::FirstRun;
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() * 0.15).clamp(40.0, 160.0));
                ui.allocate_ui_with_layout(
                    egui::vec2(440.0, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        Frame::new()
                            .fill(theme::PANEL)
                            .corner_radius(24)
                            .inner_margin(Margin::same(36))
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .shadow(egui::Shadow {
                                offset: [0, 24],
                                blur: 64,
                                spread: 0,
                                color: Color32::from_black_alpha(25),
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());

                                ui.horizontal(|ui| {
                                    brand_mark(ui, 44.0);
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.label(theme::rich_semibold("Maildesk", 24.0, theme::TEXT));
                                        ui.label(
                                            RichText::new("Private. Local. Simple.")
                                                .size(13.0)
                                                .color(theme::MUTED),
                                        );
                                    });
                                });
                                ui.add_space(24.0);

                                let mut submit = false;
                                if first_run {
                                    ui.label(theme::rich_semibold(
                                        "Secure your mail",
                                        26.0,
                                        theme::TEXT,
                                    ));
                                    ui.add_space(4.0);
                                    ui.add(
                                        Label::new(
                                            RichText::new(
                                                "Create a master password to encrypt your accounts. Your data never leaves this computer.",
                                            )
                                            .size(14.0)
                                            .color(theme::TEXT_SOFT),
                                        )
                                        .wrap(),
                                    );
                                    ui.add_space(20.0);
                                    field_label(ui, "Master password");
                                    let r1 = theme::password_input(
                                        ui,
                                        &mut app.master_input,
                                        "At least 8 characters",
                                    );
                                    ui.add_space(8.0);
                                    field_label(ui, "Confirm password");
                                    let r2 = theme::password_input(
                                        ui,
                                        &mut app.master_confirm,
                                        "Type it again",
                                    );
                                    if let Some(error) = &app.auth_error {
                                        ui.add_space(8.0);
                                        error_box(ui, error);
                                    }
                                    ui.add_space(16.0);
                                    let clicked = theme::primary_button(ui, "Create secure vault").clicked();
                                    if clicked || (r2.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                                        submit = true;
                                    }
                                    let _ = r1;
                                } else {
                                    ui.label(theme::rich_semibold(
                                        "Welcome back",
                                        26.0,
                                        theme::TEXT,
                                    ));
                                    ui.add_space(4.0);
                                    ui.add(
                                        Label::new(
                                            RichText::new(
                                                "Enter your master password to unlock your mailboxes.",
                                            )
                                            .size(14.0)
                                            .color(theme::TEXT_SOFT),
                                        )
                                        .wrap(),
                                    );
                                    ui.add_space(20.0);
                                    field_label(ui, "Master password");
                                    let r = theme::password_input(
                                        ui,
                                        &mut app.master_input,
                                        "Your master password",
                                    );
                                    if let Some(error) = &app.auth_error {
                                        ui.add_space(8.0);
                                        error_box(ui, error);
                                    }
                                    ui.add_space(16.0);
                                    let clicked = theme::primary_button(ui, "Unlock Maildesk").clicked();
                                    if clicked
                                        || (r.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter)))
                                    {
                                        submit = true;
                                    }
                                }

                                if submit {
                                    if first_run {
                                        app.create_vault(ctx);
                                    } else {
                                        app.unlock_vault(ctx);
                                    }
                                }
                            });

                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("🔒 Encrypted with Argon2id + AES-256-GCM")
                                    .size(12.0)
                                    .color(theme::SUBTLE),
                            );
                        });
                    },
                );
            });
        });
}

fn privacy_points(ui: &mut Ui, points: &[&str]) {
    for point in points {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("●")
                    .size(7.0)
                    .color(theme::ACCENT),
            );
            ui.add(
                Label::new(RichText::new(*point).size(12.0).color(theme::MUTED)).wrap(),
            );
        });
    }
}

// ---------------------------------------------------------------------------
// Add account modal
// ---------------------------------------------------------------------------

fn provider_card_compact(ui: &mut Ui, provider: Provider, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(128.0, 48.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = response.hovered();
    let painter = ui.painter();
    
    let fill = if selected {
        theme::ACCENT_SOFT
    } else if hovered {
        theme::HOVER
    } else {
        theme::PANEL_ALT
    };
    let stroke = if selected {
        Stroke::new(1.5_f32, theme::ACCENT)
    } else if hovered {
        Stroke::new(1.0_f32, theme::tint(theme::ACCENT, 110))
    } else {
        Stroke::new(1.0_f32, theme::BORDER)
    };
    
    painter.rect_filled(rect, 10.0, fill);
    painter.rect_stroke(rect, 10.0, stroke, StrokeKind::Inside);

    let color = theme::provider_color(provider);
    let avatar_center = egui::pos2(rect.left() + 20.0, rect.center().y);
    painter.circle_filled(avatar_center, 10.0, theme::tint(color, 45));
    painter.text(
        avatar_center,
        Align2::CENTER_CENTER,
        provider.initial(),
        FontId::new(10.0, theme::semibold_family()),
        color,
    );
    
    painter.text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        provider.short_label(),
        FontId::new(13.0, theme::medium_family()),
        if selected { theme::ACCENT_TEXT } else { theme::TEXT },
    );
    
    response
}



fn method_tab(ui: &mut Ui, text: &str, active: bool) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .family(theme::medium_family())
                .size(12.5)
                .color(if active { theme::ACCENT_TEXT } else { theme::TEXT_SOFT }),
        )
        .fill(if active {
            theme::ACCENT_SOFT
        } else {
            Color32::TRANSPARENT
        })
        .stroke(Stroke::new(
            1.0_f32,
            if active {
                theme::tint(theme::ACCENT, 90)
            } else {
                theme::BORDER
            },
        ))
        .corner_radius(20)
        .min_size(egui::vec2(0.0, 32.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn oauth_help(ui: &mut Ui, provider: Provider) {
    let steps: &[&str] = match provider {
        Provider::Google => &[
            "1. Visit the Google Cloud Console.",
            "2. Create a new Project and go to APIs & Services → Credentials.",
            "3. Create OAuth 2.0 Client ID → Desktop app.",
            "4. Copy the Client ID and Secret to Maildesk.",
        ],
        Provider::Microsoft => &[
            "1. Visit the Microsoft Azure Portal → App registrations.",
            "2. Register a new app (Multitenant + Personal accounts).",
            "3. Authentication → Add Platform → Mobile and desktop applications.",
            "4. Add redirect URI: http://localhost",
        ],
        _ => &[],
    };
    Frame::new()
        .fill(theme::PANEL_ALT)
        .corner_radius(10)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for step in steps {
                ui.label(RichText::new(*step).size(12.5).color(theme::TEXT_SOFT));
                ui.add_space(2.0);
            }
            if provider == Provider::Microsoft {
                if theme::ghost_button(ui, "📋 Copy redirect URI: http://localhost").clicked() {
                    ui.ctx().copy_text("http://localhost".to_string());
                }
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Tip: Most people find App Passwords much easier and faster to set up.").size(12.0).color(theme::ACCENT_TEXT).family(theme::medium_family()));
        });
}

fn password_provider_note(provider: Provider) -> Option<(&'static str, &'static str)> {
    match provider {
        Provider::Google => Some((
            "✨",
            "Easiest way: Use an App Password. Enable 2-Step Verification in your Google Account, then search for 'App Passwords'. Create one for 'Mail' and paste it here.",
        )),
        Provider::Microsoft => Some((
            "💡",
            "Outlook.com and Microsoft 365 work best with Sign-in (OAuth). If you want to use a password, make sure IMAP is enabled in your Outlook.com settings.",
        )),
        Provider::Proton => Some((
            "i",
            "Proton requires Proton Mail Bridge running on this PC. Use the Bridge password from Mailbox details.",
        )),
        Provider::ICloud => Some((
            "i",
            "Use an app-specific password from your Apple Account settings.",
        )),
        Provider::Yahoo => Some((
            "i",
            "Generate an app password in your Yahoo Account Security settings.",
        )),
        Provider::Fastmail => Some((
            "i",
            "Create an app password in Fastmail Settings → Privacy & Security.",
        )),
        Provider::Custom => None,
    }
}

fn server_settings(ui: &mut Ui, state: &mut AddAccountState) {
    ui.add_space(2.0);
    let toggle_text = if state.show_servers {
        "Hide server settings"
    } else {
        "Show server settings"
    };
    if theme::ghost_button(ui, toggle_text).clicked() {
        state.show_servers = !state.show_servers;
    }
    if !state.show_servers {
        return;
    }
    Frame::new()
        .fill(theme::PANEL_ALT)
        .corner_radius(12)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            field_label(ui, "IMAP server");
            ui.horizontal(|ui| {
                let host_width = (ui.available_width() - 150.0).max(180.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(host_width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(host_width);
                        theme::text_input(ui, &mut state.imap_host, "imap.example.com");
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(72.0, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(72.0);
                        theme::text_input(ui, &mut state.imap_port, "993");
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(110.0, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(110.0);
                        egui::ComboBox::from_id_salt(("imap-security", state.provider as u8))
                            .width(110.0)
                            .selected_text(state.imap_sec.label())
                            .show_ui(ui, |ui| {
                                for security in Security::ALL {
                                    ui.selectable_value(
                                        &mut state.imap_sec,
                                        security,
                                        security.label(),
                                    );
                                }
                            });
                    },
                );
            });
            ui.add_space(4.0);
            field_label(ui, "SMTP server");
            ui.horizontal(|ui| {
                let host_width = (ui.available_width() - 150.0).max(180.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(host_width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(host_width);
                        theme::text_input(ui, &mut state.smtp_host, "smtp.example.com");
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(72.0, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(72.0);
                        theme::text_input(ui, &mut state.smtp_port, "587");
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(110.0, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(110.0);
                        egui::ComboBox::from_id_salt(("smtp-security", state.provider as u8))
                            .width(110.0)
                            .selected_text(state.smtp_sec.label())
                            .show_ui(ui, |ui| {
                                for security in Security::ALL {
                                    ui.selectable_value(
                                        &mut state.smtp_sec,
                                        security,
                                        security.label(),
                                    );
                                }
                            });
                    },
                );
            });
            ui.add_space(4.0);
            field_label(ui, "Username (optional)");
            theme::text_input(ui, &mut state.username, "Defaults to your email address");
            if state.provider == Provider::Proton {
                ui.add_space(4.0);
                note_box(
                    ui,
                    "🔒",
                    "The local Bridge certificate is accepted only because this account connects to 127.0.0.1.",
                    theme::WARNING_SOFT,
                    theme::WARNING,
                );
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new("Tip: use 993 with SSL/TLS for IMAP, and 465 with SSL/TLS or 587 with STARTTLS for SMTP.")
                    .size(11.5)
                    .color(theme::MUTED),
            );
        });
}

pub fn draw_add_account(app: &mut App, ctx: &Context) {
    let Some(mut state) = app.add_account.take() else {
        return;
    };
    let oauth = app.oauth_clients.clone();
    let max_height = (ctx.screen_rect().height() - 64.0).max(420.0);
    let mut close = false;
    let mut start_oauth = false;
    let mut submit_password = false;

    let modal_id = egui::Id::new("maildesk-add-account");
    let modal_height = (ctx.screen_rect().height() - 48.0).max(480.0);
    egui::Modal::new(modal_id)
        .area(
            egui::Modal::default_area(modal_id)
                .default_size(egui::vec2(600.0, modal_height)),
        )
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ScrollArea::vertical()
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(552.0);

                    ui.horizontal(|ui| {
                        ui.label(theme::rich_semibold("Add a mail account", 24.0, theme::TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::icon_button(ui, "×", "Close").clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(2.0);
                    ui.add(
                        Label::new(
                            RichText::new(
                                "Your data stays on your device. Connect directly to your provider.",
                            )
                            .size(13.5)
                            .color(theme::MUTED),
                        )
                        .wrap(),
                    );
                    ui.add_space(14.0);

                    let mut chosen: Option<Provider> = None;
                    egui::Grid::new("provider-grid")
                        .num_columns(4)
                        .spacing([12.0, 12.0])
                        .show(ui, |ui| {
                            let providers = [
                                Provider::Google,
                                Provider::Microsoft,
                                Provider::ICloud,
                                Provider::Yahoo,
                                Provider::Proton,
                                Provider::Fastmail,
                                Provider::Custom,
                            ];
                            for (index, provider) in providers.into_iter().enumerate() {
                                if provider_card_compact(ui, provider, state.provider == provider).clicked()
                                {
                                    chosen = Some(provider);
                                }
                                if (index + 1) % 4 == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                    if let Some(provider) = chosen {
                        state.set_provider(provider, &oauth);
                    }

                    ui.add_space(20.0);
                    theme::divider(ui);
                    ui.add_space(20.0);

                    ui.horizontal(|ui| {
                        let color = theme::provider_color(state.provider);
                        theme::avatar(ui, state.provider.initial(), color, 28.0, true);
                        ui.add_space(2.0);
                        ui.label(theme::rich_semibold(
                            format!("Connect {}", state.provider.label()),
                            17.0,
                            theme::TEXT,
                        ));
                    });
                    ui.add_space(4.0);

                    if state.provider == Provider::Google || state.provider == Provider::Microsoft {
                        let mut method_oauth = false;
                        let mut method_password = false;
                        ui.horizontal(|ui| {
                            if method_tab(
                                ui,
                                if state.provider == Provider::Google { "Sign in with Google" } else { "Sign in with Microsoft" },
                                state.method == AddMethod::OAuth,
                            )
                            .clicked()
                            {
                                method_oauth = true;
                            }
                            if method_tab(
                                ui,
                                "App password (recommended)",
                                state.method == AddMethod::Password,
                            )
                            .clicked()
                            {
                                method_password = true;
                            }
                        });
                        if method_oauth && state.method != AddMethod::OAuth {
                            state.method = AddMethod::OAuth;
                            state.error = None;
                            state.oauth_rx = None;
                            state.oauth_started = None;
                            state.show_help = false;
                            state.apply_server_defaults(&oauth);
                        } else if method_password && state.method != AddMethod::Password {
                            state.method = AddMethod::Password;
                            state.error = None;
                            state.oauth_rx = None;
                            state.oauth_started = None;
                            state.show_help = false;
                            state.apply_server_defaults(&oauth);
                        }
                        ui.add_space(10.0);
                    }

                    let oauth_provider = state.provider.oauth_provider();
                    let is_oauth = state.method == AddMethod::OAuth && oauth_provider.is_some();

                    if is_oauth {
                        let provider_type = oauth_provider.expect("oauth provider exists");
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("OAuth setup")
                                    .family(theme::medium_family())
                                    .size(13.5)
                                    .color(theme::TEXT_SOFT),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let text = if state.show_help {
                                    "Hide steps"
                                } else {
                                    "Show setup steps"
                                };
                                if theme::ghost_button(ui, text).clicked() {
                                    state.show_help = !state.show_help;
                                }
                            });
                        });
                        if state.show_help {
                            oauth_help(ui, state.provider);
                            ui.add_space(10.0);
                        }
                        
                        ui.columns(2, |cols| {
                            let ui = &mut cols[0];
                            field_label(ui, "Client ID");
                            theme::text_input(
                                ui,
                                &mut state.client_id,
                                "Your App Client ID",
                            );
                            
                            let ui = &mut cols[1];
                            if provider_type == crate::model::OAuthProvider::Google {
                                field_label(ui, "Client secret");
                                theme::password_input(
                                    ui,
                                    &mut state.client_secret,
                                    "Your Client Secret",
                                );
                            } else {
                                field_label(ui, "Email hint (optional)");
                                theme::text_input(
                                    ui,
                                    &mut state.email,
                                    "you@example.com",
                                );
                            }
                        });
                        
                        if provider_type == crate::model::OAuthProvider::Google {
                            ui.add_space(4.0);
                            field_label(ui, "Email hint (optional)");
                            theme::text_input(
                                ui,
                                &mut state.email,
                                "you@example.com",
                            );
                        }

                        ui.add_space(12.0);
                        if state.oauth_pending() {
                            Frame::new()
                                .fill(theme::ACCENT_SOFT)
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(16, 12))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            Spinner::new().size(18.0).color(theme::ACCENT),
                                        );
                                        ui.add(
                                            Label::new(
                                                RichText::new(
                                                    "Continue in your web browser. This window will update when done.",
                                                )
                                                .size(13.0)
                                                .color(theme::ACCENT_TEXT),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });
                            ui.add_space(8.0);
                        }
                        if let Some(error) = &state.error {
                            error_box(ui, error);
                            ui.add_space(8.0);
                        }
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let label = if state.oauth_pending() {
                                    "Waiting..."
                                } else if provider_type == crate::model::OAuthProvider::Google {
                                    "Sign in with Google"
                                } else {
                                    "Sign in with Microsoft"
                                };
                                ui.add_enabled_ui(!state.oauth_pending(), |ui| {
                                    if theme::primary_button(ui, label).clicked() {
                                        start_oauth = true;
                                    }
                                });
                                if theme::secondary_button(ui, "Cancel").clicked() {
                                    close = true;
                                }
                            });
                        });
                    } else {
                        if let Some((icon, note)) = password_provider_note(state.provider) {
                            note_box(
                                ui,
                                icon,
                                note,
                                if state.provider == Provider::Proton {
                                    theme::WARNING_SOFT
                                } else {
                                    theme::ACCENT_SOFT
                                },
                                if state.provider == Provider::Proton {
                                    theme::WARNING
                                } else {
                                    theme::ACCENT_TEXT
                                },
                            );
                            ui.add_space(12.0);
                        }
                        
                        ui.columns(2, |cols| {
                            let ui = &mut cols[0];
                            field_label(ui, "Email address");
                            theme::text_input(ui, &mut state.email, "you@example.com");
                            
                            let ui = &mut cols[1];
                            field_label(
                                ui,
                                if state.provider == Provider::Proton {
                                    "Bridge password"
                                } else {
                                    "App password"
                                },
                            );
                            let hint = if state.provider.requires_bridge() {
                                "Password from Proton Mail Bridge → Mailbox details"
                            } else if state.provider == Provider::Google {
                                "16-character app password"
                            } else if state.provider == Provider::Custom {
                                "Password or app password"
                            } else {
                                "App password from your provider"
                            };
                            theme::password_input(ui, &mut state.password, hint);
                        });
                        
                        ui.add_space(8.0);
                        field_label(ui, "Display name (optional)");
                        theme::text_input(ui, &mut state.display_name, "Your name as it appears on sent mail");
                        
                        ui.add_space(12.0);
                        server_settings(ui, &mut state);

                        if let Some(error) = &state.error {
                            ui.add_space(8.0);
                            error_box(ui, error);
                        }
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::primary_button(ui, "Add account").clicked() {
                                    submit_password = true;
                                }
                                if theme::secondary_button(ui, "Cancel").clicked() {
                                    close = true;
                                }
                            });
                        });
                    }
                });
        });

    if close {
        return;
    }
    app.add_account = Some(state);
    if start_oauth {
        if let Err(error) = app.start_oauth(ctx) {
            if let Some(form) = app.add_account.as_mut() {
                form.error = Some(error);
            }
        }
    }
    if submit_password {
        if let Some(form) = app.add_account.take() {
            if let Err(error) = app.add_password_account(ctx, &form) {
                let mut form = form;
                form.error = Some(error);
                app.add_account = Some(form);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Settings modal
// ---------------------------------------------------------------------------

fn section_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .family(theme::semibold_family())
            .size(10.5)
            .color(theme::MUTED),
    );
}

pub fn draw_settings(app: &mut App, ctx: &Context) {
    let max_height = (ctx.screen_rect().height() - 64.0).max(420.0);
    let mut close = false;
    let mut lock_now = false;
    let mut open_add = false;
    let mut copy_path = false;
    let mut change_pw = false;
    let mut remove_id: Option<String> = None;

    let modal_id = egui::Id::new("maildesk-settings");
    let modal_height = (ctx.screen_rect().height() - 48.0).max(420.0);
    egui::Modal::new(modal_id)
        .area(
            egui::Modal::default_area(modal_id)
                .default_size(egui::vec2(668.0, modal_height)),
        )
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ScrollArea::vertical()
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(620.0);
                    ui.horizontal(|ui| {
                        ui.label(theme::rich_semibold("Settings & privacy", 22.0, theme::TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::icon_button(ui, "×", "Close").clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(4.0);

                    section_label(ui, "Local vault");
                    theme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(theme::rich_medium(
                            "Everything sensitive is locked in one encrypted file.",
                            13.5,
                            theme::TEXT,
                        ));
                        ui.add_space(2.0);
                        ui.add(
                            Label::new(
                                RichText::new(app.vault_path.display().to_string())
                                    .family(egui::FontFamily::Monospace)
                                    .size(11.5)
                                    .color(theme::TEXT_SOFT),
                            )
                            .wrap(),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("Argon2id key derivation · AES-256-GCM encryption · stored only on this device")
                                .size(11.5)
                                .color(theme::MUTED),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if theme::secondary_button(ui, "🔒  Lock vault now").clicked() {
                                lock_now = true;
                            }
                            if theme::ghost_button(ui, "Copy vault path").clicked() {
                                copy_path = true;
                            }
                        });
                    });

                    ui.add_space(10.0);
                    section_label(ui, "Change master password");
                    theme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let two_cols = ui.available_width() > 480.0;
                        let mut draw_current = |ui: &mut Ui| {
                            field_label(ui, "Current password");
                            theme::password_input(
                                ui,
                                &mut app.settings_pw_current,
                                "Current master password",
                            );
                        };
                        let mut draw_new = |ui: &mut Ui| {
                            field_label(ui, "New password");
                            theme::password_input(
                                ui,
                                &mut app.settings_pw_new,
                                "At least 8 characters",
                            );
                        };
                        let mut draw_confirm = |ui: &mut Ui| {
                            field_label(ui, "Confirm new password");
                            theme::password_input(
                                ui,
                                &mut app.settings_pw_confirm,
                                "Type the new password again",
                            );
                        };
                        if two_cols {
                            ui.columns(2, |cols| {
                                draw_current(&mut cols[0]);
                                draw_new(&mut cols[0]);
                                draw_confirm(&mut cols[1]);
                            });
                        } else {
                            draw_current(ui);
                            ui.add_space(4.0);
                            draw_new(ui);
                            ui.add_space(4.0);
                            draw_confirm(ui);
                        }
                        if let Some((ok, message)) = &app.settings_pw_message {
                            ui.add_space(6.0);
                            if *ok {
                                note_box(ui, "✓", message, theme::SUCCESS_SOFT, theme::SUCCESS);
                            } else {
                                error_box(ui, message);
                            }
                        }
                        ui.add_space(8.0);
                        if theme::secondary_button(ui, "Update password").clicked() {
                            change_pw = true;
                        }
                    });

                    ui.add_space(10.0);
                    section_label(ui, "Connected accounts");
                    theme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if app.accounts.is_empty() {
                            ui.label(
                                RichText::new("No accounts are connected yet.")
                                    .size(13.0)
                                    .color(theme::MUTED),
                            );
                        } else {
                            let accounts = app.accounts.clone();
                            for (index, account) in accounts.iter().enumerate() {
                                if index > 0 {
                                    ui.add_space(4.0);
                                    theme::divider(ui);
                                    ui.add_space(4.0);
                                }
                                ui.horizontal(|ui| {
                                    theme::avatar(
                                        ui,
                                        account.provider.initial(),
                                        theme::provider_color(account.provider),
                                        32.0,
                                        false,
                                    );
                                    ui.vertical(|ui| {
                                        ui.label(theme::rich_medium(
                                            &account.name,
                                            13.5,
                                            theme::TEXT,
                                        ));
                                        ui.label(
                                            RichText::new(&account.email)
                                                .size(12.0)
                                                .color(theme::MUTED),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if theme::ghost_button(ui, "Remove").clicked() {
                                            remove_id = Some(account.id.clone());
                                        }
                                        let auth_label = if account.is_oauth() {
                                            "OAuth"
                                        } else if account.provider.requires_bridge() {
                                            "Bridge"
                                        } else {
                                            "Password"
                                        };
                                        theme::chip(
                                            ui,
                                            &format!("{} · {}", account.provider.short_label(), auth_label),
                                            theme::tint(theme::provider_color(account.provider), 26),
                                            theme::provider_color(account.provider),
                                        );
                                    });
                                });
                            }
                        }
                        ui.add_space(8.0);
                        if theme::soft_button(ui, "+  Add another account").clicked() {
                            open_add = true;
                        }
                    });

                    ui.add_space(10.0);
                    section_label(ui, "Privacy by design");
                    theme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        privacy_points(
                            ui,
                            &[
                                "Maildesk talks straight to your mail servers. There is no Maildesk server, no analytics and no telemetry.",
                                "Passwords, app passwords and OAuth refresh tokens live only in the encrypted vault on this PC.",
                                "Messages and attachments stay in memory while the app is open. No mail cache is written to disk.",
                                "HTML mail is converted to plain text locally. Remote images, web fonts and tracking pixels are never loaded.",
                                "Google and Microsoft sign-in opens the provider's own page in your default browser. The token exchange goes directly to the provider.",
                            ],
                        );
                    });

                    ui.add_space(10.0);
                    section_label(ui, "Provider notes");
                    theme::card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            Label::new(
                                RichText::new(
                                    "Gmail: use OAuth with your own desktop client, or a Google app password. Outlook.com and Microsoft 365: OAuth only; IMAP must be enabled for Outlook.com. Proton Mail: requires Proton Mail Bridge (paid plan) running on this PC, with the Bridge password. iCloud, Yahoo and Fastmail: use an app-specific password. Any other IMAP/SMTP server: choose Other and enter its settings.",
                                )
                                .size(12.0)
                                .color(theme::TEXT_SOFT),
                            )
                            .wrap(),
                        );
                    });

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::secondary_button(ui, "Close").clicked() {
                                close = true;
                            }
                        });
                    });
                });
        });

    if change_pw {
        app.change_master_password();
    }
    if copy_path {
        ctx.copy_text(app.vault_path.display().to_string());
        app.toast(ToastKind::Info, "Vault path copied to the clipboard.");
    }
    if lock_now {
        app.settings_open = false;
        app.lock_vault();
        return;
    }
    if open_add {
        app.settings_open = false;
        app.add_account = Some(AddAccountState::new(&app.oauth_clients));
        return;
    }
    if let Some(id) = remove_id {
        app.confirm = Some(ConfirmAction::RemoveAccount(id));
    }
    if close {
        app.settings_open = false;
    }
}

// ---------------------------------------------------------------------------
// Confirmation modal
// ---------------------------------------------------------------------------

pub fn draw_confirm(app: &mut App, ctx: &Context, action: ConfirmAction) {
    let (title, message, confirm_label, email) = match &action {
        ConfirmAction::DeleteForever(_) => (
            "Delete this message permanently?",
            "This cannot be undone. The message will be removed from the server and cannot be restored from Trash.",
            "Delete forever",
            None,
        ),
        ConfirmAction::RemoveAccount(id) => (
            "Remove this account?",
            "Maildesk will stop syncing this account and delete its saved password or sign-in tokens from the local vault. Mail on the server is not changed.",
            "Remove account",
            Some(app.account_email(id)),
        ),
        ConfirmAction::DiscardCompose => (
            "Discard this message?",
            "The text in this window will be lost. Save it as a draft first if you want to keep it.",
            "Discard",
            None,
        ),
    };
    let mut close = false;
    let mut confirmed = false;

    egui::Modal::new(egui::Id::new("maildesk-confirm"))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ui.set_width(430.0);
            ui.horizontal(|ui| {
                ui.label(theme::rich_semibold(title, 19.0, theme::TEXT));
            });
            ui.add_space(4.0);
            if let Some(email) = &email {
                ui.label(theme::rich_medium(email, 13.5, theme::TEXT));
                ui.add_space(2.0);
            }
            ui.add(
                Label::new(RichText::new(message).size(13.0).color(theme::TEXT_SOFT)).wrap(),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::danger_button(ui, confirm_label).clicked() {
                        confirmed = true;
                    }
                    if theme::secondary_button(ui, "Cancel").clicked() {
                        close = true;
                    }
                });
            });
        });

    if confirmed {
        app.confirm = None;
        match action {
            ConfirmAction::DeleteForever(key) => {
                app.send_to(
                    &key.account_id,
                    WorkerCommand::DeleteForever { key: key.clone() },
                );
            }
            ConfirmAction::RemoveAccount(id) => app.remove_account(&id),
            ConfirmAction::DiscardCompose => app.compose = None,
        }
    } else if close {
        app.confirm = None;
    }
}
