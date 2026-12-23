pub mod auth;
pub mod compose;
pub mod main_view;

use crate::app::App;
use crate::theme::{self, ToastKind};
use eframe::egui::{self, Align2, Context, Label, Order, RichText, Sense};

pub fn draw_auth(app: &mut App, ctx: &Context) {
    auth::draw_auth_screen(app, ctx);
}

pub fn draw(app: &mut App, ctx: &Context) {
    main_view::draw(app, ctx);
    let overlay_open = app.add_account.is_some() || app.settings_open || app.confirm.is_some();
    if app.compose.is_some() && !overlay_open {
        compose::draw_compose(app, ctx);
    }
    if app.add_account.is_some() {
        auth::draw_add_account(app, ctx);
    }
    if app.settings_open && app.add_account.is_none() {
        auth::draw_settings(app, ctx);
    }
    if let Some(action) = app.confirm.clone() {
        auth::draw_confirm(app, ctx, action);
    }
    draw_toast(app, ctx);
}

fn draw_toast(app: &mut App, ctx: &Context) {
    let Some(toast) = app.toast.clone() else {
        return;
    };
    let mut dismiss = false;
    egui::Area::new(egui::Id::new("maildesk-toast"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0.0, -22.0])
        .show(ctx, |ui| {
            let response = theme::toast_frame(toast.kind)
                .show(ui, |ui| {
                    ui.set_max_width(620.0);
                    ui.horizontal(|ui| {
                        let (icon, icon_color) = match toast.kind {
                            ToastKind::Success => ("✓", theme::LIME),
                            ToastKind::Error => ("!", egui::Color32::from_rgb(255, 178, 166)),
                            ToastKind::Warning => ("!", egui::Color32::from_rgb(255, 214, 140)),
                            ToastKind::Info => ("i", egui::Color32::from_rgb(225, 235, 229)),
                        };
                        ui.label(
                            RichText::new(icon)
                                .family(theme::bold_family())
                                .size(15.0)
                                .color(icon_color),
                        );
                        ui.add(
                            Label::new(
                                RichText::new(&toast.text)
                                    .size(13.5)
                                    .color(egui::Color32::from_rgb(244, 247, 245)),
                            )
                            .wrap(),
                        );
                    });
                })
                .response
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Click to dismiss");
            if response.clicked() {
                dismiss = true;
            }
        });
    if dismiss {
        app.toast = None;
    }
}
