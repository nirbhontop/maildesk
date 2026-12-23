use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Margin, Response, RichText, Sense, Shadow, Stroke, TextStyle, Ui,
};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

pub const BG: Color32 = Color32::from_rgb(248, 249, 247);
pub const PANEL: Color32 = Color32::from_rgb(255, 255, 255);
pub const PANEL_ALT: Color32 = Color32::from_rgb(251, 252, 250);
pub const BORDER: Color32 = Color32::from_rgb(222, 228, 221);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(234, 238, 233);
pub const TEXT: Color32 = Color32::from_rgb(18, 26, 22);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(72, 88, 80);
pub const MUTED: Color32 = Color32::from_rgb(100, 115, 107);
pub const SUBTLE: Color32 = Color32::from_rgb(145, 158, 150);
pub const INPUT_BG: Color32 = Color32::from_rgb(255, 255, 255);
pub const HOVER: Color32 = Color32::from_rgb(242, 247, 243);
pub const SELECTED_ROW: Color32 = Color32::from_rgb(235, 245, 239);

pub const ACCENT: Color32 = Color32::from_rgb(28, 103, 85);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(22, 88, 72);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(224, 243, 235);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(16, 78, 64);
pub const LIME: Color32 = Color32::from_rgb(190, 235, 80);

pub const SIDEBAR_BG: Color32 = Color32::from_rgb(12, 18, 16);
pub const SIDEBAR_BG_DEEP: Color32 = Color32::from_rgb(8, 12, 10);
pub const SIDEBAR_HOVER: Color32 = Color32::from_rgb(24, 34, 30);
pub const SIDEBAR_SELECTED: Color32 = Color32::from_rgb(32, 44, 40);
pub const SIDEBAR_TEXT: Color32 = Color32::from_rgb(240, 244, 241);
pub const SIDEBAR_MUTED: Color32 = Color32::from_rgb(130, 145, 138);
pub const SIDEBAR_FAINT: Color32 = Color32::from_rgb(80, 95, 88);

pub const STAR: Color32 = Color32::from_rgb(235, 180, 60);
pub const DANGER: Color32 = Color32::from_rgb(210, 60, 50);
pub const DANGER_SOFT: Color32 = Color32::from_rgb(255, 238, 235);
pub const WARNING: Color32 = Color32::from_rgb(180, 120, 30);
pub const WARNING_SOFT: Color32 = Color32::from_rgb(255, 248, 230);
pub const SUCCESS: Color32 = Color32::from_rgb(28, 103, 85);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(224, 243, 235);

pub fn provider_color(provider: crate::model::Provider) -> Color32 {
    use crate::model::Provider::*;
    match provider {
        Google => Color32::from_rgb(202, 72, 58),
        Microsoft => Color32::from_rgb(18, 103, 192),
        Proton => Color32::from_rgb(104, 78, 214),
        ICloud => Color32::from_rgb(92, 110, 128),
        Yahoo => Color32::from_rgb(118, 72, 182),
        Fastmail => Color32::from_rgb(30, 111, 194),
        Custom => ACCENT,
    }
}

pub fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn sender_color(seed: &str) -> Color32 {
    let palette: [Color32; 8] = [
        Color32::from_rgb(31, 111, 92),
        Color32::from_rgb(53, 100, 160),
        Color32::from_rgb(144, 88, 52),
        Color32::from_rgb(112, 82, 160),
        Color32::from_rgb(160, 78, 96),
        Color32::from_rgb(50, 118, 128),
        Color32::from_rgb(120, 104, 50),
        Color32::from_rgb(86, 108, 70),
    ];
    let mut hash: u32 = 2166136261;
    for byte in seed.trim().to_ascii_lowercase().as_bytes() {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(16777619);
    }
    palette[(hash as usize) % palette.len()]
}

// ---------------------------------------------------------------------------
// Fonts and style
// ---------------------------------------------------------------------------

pub fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn medium_family() -> FontFamily {
    FontFamily::Name("medium".into())
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn rich_semibold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .family(semibold_family())
        .size(size)
        .color(color)
}

pub fn rich_medium(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .family(medium_family())
        .size(size)
        .color(color)
}

pub fn rich_bold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .family(bold_family())
        .size(size)
        .color(color)
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter-regular".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter-medium".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter-semibold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter-bold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Bold.ttf"
        ))),
    );

    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let proportional = fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .expect("default proportional family exists");
    proportional.insert(0, "inter-regular".to_owned());

    let mut medium = vec!["inter-medium".to_owned(), "inter-regular".to_owned()];
    medium.extend(fallback.clone());
    fonts.families.insert(medium_family(), medium);

    let mut semibold = vec!["inter-semibold".to_owned(), "inter-regular".to_owned()];
    semibold.extend(fallback.clone());
    fonts.families.insert(semibold_family(), semibold);

    let mut bold = vec!["inter-bold".to_owned(), "inter-semibold".to_owned()];
    bold.extend(fallback);
    fonts.families.insert(bold_family(), bold);

    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = INPUT_BG;
    style.visuals.faint_bg_color = HOVER;
    style.visuals.code_bg_color = PANEL_ALT;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.warn_fg_color = WARNING;
    style.visuals.error_fg_color = DANGER;
    style.visuals.selection.bg_fill = tint(ACCENT, 55);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.window_corner_radius = CornerRadius::same(16);
    style.visuals.menu_corner_radius = CornerRadius::same(10);
    style.visuals.window_shadow = Shadow {
        offset: [0, 18],
        blur: 48,
        spread: 0,
        color: Color32::from_black_alpha(60),
    };
    style.visuals.popup_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(35),
    };

    let widgets = &mut style.visuals.widgets;
    widgets.noninteractive.bg_fill = PANEL;
    widgets.noninteractive.weak_bg_fill = PANEL;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.noninteractive.corner_radius = CornerRadius::same(10);

    widgets.inactive.bg_fill = INPUT_BG;
    widgets.inactive.weak_bg_fill = INPUT_BG;
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.inactive.corner_radius = CornerRadius::same(10);

    widgets.hovered.bg_fill = HOVER;
    widgets.hovered.weak_bg_fill = HOVER;
    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, tint(ACCENT, 90));
    widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.hovered.corner_radius = CornerRadius::same(10);

    widgets.active.bg_fill = ACCENT_SOFT;
    widgets.active.weak_bg_fill = ACCENT_SOFT;
    widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.active.corner_radius = CornerRadius::same(10);

    widgets.open.bg_fill = HOVER;
    widgets.open.weak_bg_fill = HOVER;
    widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
    widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    widgets.open.corner_radius = CornerRadius::same(10);

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 8.0);
    style.spacing.interact_size = egui::vec2(36.0, 34.0);
    style.spacing.menu_margin = Margin::same(6);
    style.spacing.window_margin = Margin::same(0);
    style.spacing.combo_width = 160.0;

    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, medium_family()),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(24.0, semibold_family()),
    );

    ctx.set_style(style);
}

// ---------------------------------------------------------------------------
// Reusable frames and widgets
// ---------------------------------------------------------------------------

pub fn modal_frame() -> Frame {
    Frame::new()
        .fill(PANEL)
        .corner_radius(18)
        .inner_margin(Margin::same(24))
        .shadow(Shadow {
            offset: [0, 20],
            blur: 56,
            spread: 0,
            color: Color32::from_black_alpha(75),
        })
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(PANEL)
        .corner_radius(14)
        .inner_margin(Margin::same(16))
        .stroke(Stroke::new(1.0_f32, BORDER))
}

pub fn input_frame(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(INPUT_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

pub fn text_input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    let mut response = None;
    input_frame(ui, |ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(value)
                .frame(false)
                .hint_text(RichText::new(hint).color(SUBTLE).size(13.5))
                .desired_width(f32::INFINITY)
                .font(FontId::new(14.0, FontFamily::Proportional)),
        );
        response = Some(resp);
    });
    response.expect("response is set")
}

pub fn password_input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    let mut response = None;
    input_frame(ui, |ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(value)
                .frame(false)
                .password(true)
                .hint_text(RichText::new(hint).color(SUBTLE).size(13.5))
                .desired_width(f32::INFINITY)
                .font(FontId::new(14.0, FontFamily::Proportional)),
        );
        response = Some(resp);
    });
    response.expect("response is set")
}

pub fn multiline_input(ui: &mut Ui, value: &mut String, hint: &str, rows: usize) -> Response {
    let mut response = None;
    Frame::new()
        .fill(INPUT_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let resp = ui.add(
                egui::TextEdit::multiline(value)
                    .frame(false)
                    .hint_text(RichText::new(hint).color(SUBTLE).size(13.5))
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .font(FontId::new(14.0, FontFamily::Proportional)),
            );
            response = Some(resp);
        });
    response.expect("response is set")
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .family(medium_family())
                .size(14.0)
                .color(Color32::WHITE),
        )
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(10)
        .min_size(egui::vec2(0.0, 38.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .family(medium_family())
                .size(13.5)
                .color(TEXT),
        )
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(10)
        .min_size(egui::vec2(0.0, 36.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn soft_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .family(medium_family())
                .size(13.5)
                .color(ACCENT_TEXT),
        )
        .fill(ACCENT_SOFT)
        .stroke(Stroke::NONE)
        .corner_radius(10)
        .min_size(egui::vec2(0.0, 36.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .family(medium_family())
                .size(13.5)
                .color(Color32::WHITE),
        )
        .fill(DANGER)
        .stroke(Stroke::NONE)
        .corner_radius(10)
        .min_size(egui::vec2(0.0, 36.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .family(medium_family())
                .size(13.5)
                .color(TEXT_SOFT),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(8),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn icon_button(ui: &mut Ui, glyph: &str, tooltip: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(glyph).size(16.0).color(TEXT_SOFT))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .min_size(egui::vec2(34.0, 34.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .on_hover_text(tooltip)
}

pub fn chip(ui: &mut Ui, text: &str, fill: Color32, color: Color32) {
    Frame::new()
        .fill(fill)
        .corner_radius(20)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .family(medium_family())
                    .size(11.0)
                    .color(color),
            );
        });
}

pub fn avatar(ui: &mut Ui, label: &str, color: Color32, size: f32, solid: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    let (bg, fg) = if solid {
        (color, Color32::WHITE)
    } else {
        (tint(color, 34), color)
    };
    ui.painter().circle_filled(rect.center(), size / 2.0, bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(size * 0.36, semibold_family()),
        fg,
    );
}

pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER_SOFT);
}

// ---------------------------------------------------------------------------
// Sidebar widgets
// ---------------------------------------------------------------------------

pub fn sidebar_item(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    selected: bool,
    badge: Option<u32>,
    indent: f32,
    small: bool,
) -> Response {
    let height = if small { 29.0 } else { 36.0 };
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = response.hovered();
    let painter = ui.painter();

    if selected {
        painter.rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 10.0, SIDEBAR_SELECTED);
    } else if hovered {
        painter.rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 10.0, SIDEBAR_HOVER);
    }

    let icon_color = if selected {
        LIME
    } else if hovered {
        SIDEBAR_TEXT
    } else {
        SIDEBAR_MUTED
    };
    let label_color = if selected {
        Color32::WHITE
    } else if hovered {
        SIDEBAR_TEXT
    } else {
        SIDEBAR_MUTED
    };

    let left = rect.left() + 13.0 + indent;
    let icon_size = if small { 12.5 } else { 14.5 };
    painter.text(
        egui::pos2(left, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        FontId::new(icon_size, FontFamily::Proportional),
        icon_color,
    );

    let badge_value = badge.filter(|n| *n > 0);
    let badge_reserved = if badge_value.is_some() { 38.0 } else { 0.0 };
    let label_x = left + 24.0;
    let label_width = (rect.right() - 10.0 - label_x - badge_reserved).max(24.0);
    let max_chars = ((label_width / 7.0).floor() as usize).max(4);
    let shown = crate::util::truncate_chars(label, max_chars);
    painter.text(
        egui::pos2(label_x, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        FontId::new(if small { 12.5 } else { 13.5 }, FontFamily::Proportional),
        label_color,
    );

    if let Some(count) = badge_value {
        let text = if count > 99 { "99+".to_string() } else { count.to_string() };
        let badge_galley = painter.layout_no_wrap(
            text.clone(),
            FontId::new(10.5, semibold_family()),
            SIDEBAR_BG_DEEP,
        );
        let badge_w = (badge_galley.size().x + 12.0).max(20.0);
        let badge_h = 18.0;
        let badge_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 10.0 - badge_w, rect.center().y - badge_h / 2.0),
            egui::vec2(badge_w, badge_h),
        );
        painter.rect_filled(badge_rect, 9.0, LIME);
        painter.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::new(10.5, semibold_family()),
            SIDEBAR_BG_DEEP,
        );
    }

    response
}

pub fn sidebar_account_header(
    ui: &mut Ui,
    label: &str,
    initial: &str,
    color: Color32,
    open: bool,
    selected: bool,
    has_error: bool,
) -> (Response, Response) {
    let height = 40.0;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let toggle_rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - 42.0, rect.max.y));
    let main_rect = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.min.y), egui::pos2(rect.right() - 42.0, rect.max.y));
    let main = ui.interact(main_rect, ui.id().with(("acct-main", label)), Sense::click());
    let toggle = ui
        .interact(toggle_rect, ui.id().with(("acct-toggle", label)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if open { "Hide folders" } else { "Show folders" });
    let main = main.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();

    if selected {
        painter.rect_filled(main_rect.shrink2(egui::vec2(0.0, 2.0)), 10.0, SIDEBAR_SELECTED);
    } else if main.hovered() {
        painter.rect_filled(main_rect.shrink2(egui::vec2(0.0, 2.0)), 10.0, SIDEBAR_HOVER);
    }

    let avatar_center = egui::pos2(rect.left() + 26.0, rect.center().y);
    painter.circle_filled(avatar_center, 11.0, tint(color, 235));
    painter.text(
        avatar_center,
        Align2::CENTER_CENTER,
        initial,
        FontId::new(10.0, semibold_family()),
        Color32::WHITE,
    );

    let label_x = rect.left() + 45.0;
    let label_width = (rect.right() - 44.0 - label_x).max(24.0);
    let max_chars = ((label_width / 6.6).floor() as usize).max(6);
    let shown = crate::util::truncate_chars(label, max_chars);
    painter.text(
        egui::pos2(label_x, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        FontId::new(12.5, medium_family()),
        if selected || main.hovered() { SIDEBAR_TEXT } else { SIDEBAR_MUTED },
    );

    if has_error {
        painter.circle_filled(
            egui::pos2(rect.right() - 50.0, rect.center().y),
            3.0,
            Color32::from_rgb(232, 122, 101),
        );
    }

    let center = toggle_rect.center();
    let chevron_color = if toggle.hovered() {
        SIDEBAR_TEXT
    } else {
        SIDEBAR_FAINT
    };
    let chevron_stroke = Stroke::new(1.5_f32, chevron_color);
    if open {
        painter.line_segment(
            [
                egui::pos2(center.x - 4.0, center.y - 1.5),
                egui::pos2(center.x, center.y + 2.5),
            ],
            chevron_stroke,
        );
        painter.line_segment(
            [
                egui::pos2(center.x, center.y + 2.5),
                egui::pos2(center.x + 4.0, center.y - 1.5),
            ],
            chevron_stroke,
        );
    } else {
        painter.line_segment(
            [
                egui::pos2(center.x - 1.5, center.y - 4.0),
                egui::pos2(center.x + 2.5, center.y),
            ],
            chevron_stroke,
        );
        painter.line_segment(
            [
                egui::pos2(center.x + 2.5, center.y),
                egui::pos2(center.x - 1.5, center.y + 4.0),
            ],
            chevron_stroke,
        );
    }

    (main, toggle)
}

pub fn toast_frame(kind: ToastKind) -> Frame {
    let (fill, stroke) = match kind {
        ToastKind::Success => (Color32::from_rgb(22, 42, 35), tint(LIME, 110)),
        ToastKind::Error => (Color32::from_rgb(73, 29, 25), Color32::from_rgb(160, 78, 66)),
        ToastKind::Warning => (Color32::from_rgb(65, 47, 18), Color32::from_rgb(170, 132, 66)),
        ToastKind::Info => (Color32::from_rgb(25, 38, 33), tint(SIDEBAR_MUTED, 90)),
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(16, 12))
        .shadow(Shadow {
            offset: [0, 10],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(80),
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Warning,
    Info,
}
