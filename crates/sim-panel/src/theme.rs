//! Aspecto del panel: una mesa de laboratorio clara, con tinta petróleo.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Theme, vec2};

pub const PANEL: Color32 = Color32::from_rgb(0xE4, 0xEA, 0xE9);
pub const PAPER: Color32 = Color32::from_rgb(0xF7, 0xFA, 0xF9);
pub const LINE: Color32 = Color32::from_rgb(0xC3, 0xCF, 0xCE);
pub const INK: Color32 = Color32::from_rgb(0x16, 0x26, 0x2B);
pub const MUTED: Color32 = Color32::from_rgb(0x4A, 0x5C, 0x61);
pub const ACCENT: Color32 = Color32::from_rgb(0x0F, 0x5B, 0x69);
pub const TINT: Color32 = Color32::from_rgb(0xC6, 0xDE, 0xDF);
pub const WARNING: Color32 = Color32::from_rgb(0x8A, 0x4B, 0x00);
pub const ERROR: Color32 = Color32::from_rgb(0x9E, 0x2A, 0x24);
/// Fondo de la vista 3D, en valores de pantalla de 0 a 1.
pub const HORIZON: [f32; 3] = [0.80, 0.86, 0.87];

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(Theme::Light);
    ctx.style_mut_of(Theme::Light, |style| {
        let font = |size| FontId::new(size, FontFamily::Proportional);
        style.text_styles = [
            (TextStyle::Small, font(12.5)),
            (TextStyle::Body, font(14.5)),
            (TextStyle::Button, font(14.5)),
            (TextStyle::Heading, font(19.0)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        style.number_formatter = egui::style::NumberFormatter::new(|value, decimals| {
            egui::emath::format_with_decimals_in_range(value, decimals).replace('.', ",")
        });
        style.spacing.item_spacing = vec2(8.0, 7.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.interact_size = vec2(44.0, 26.0);
        // Reserva su lugar en vez de tapar el contenido.
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.spacing.window_margin = Margin::same(14);

        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PAPER;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = PAPER;
        v.text_edit_bg_color = Some(PAPER);
        v.faint_bg_color = Color32::from_rgb(0xDA, 0xE3, 0xE2);
        v.weak_text_color = Some(MUTED);
        v.warn_fg_color = WARNING;
        v.error_fg_color = ERROR;
        v.selection.bg_fill = TINT;
        v.selection.stroke = Stroke::new(1.5, ACCENT);
        v.slider_trailing_fill = true;
        let radius = CornerRadius::same(4);
        let widgets = &mut v.widgets;
        for (w, fill, stroke) in [
            (&mut widgets.noninteractive, PANEL, LINE),
            (&mut widgets.inactive, PAPER, LINE),
            (&mut widgets.hovered, Color32::WHITE, ACCENT),
            (&mut widgets.active, TINT, ACCENT),
            (&mut widgets.open, PAPER, ACCENT),
        ] {
            w.corner_radius = radius;
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, stroke);
            w.fg_stroke = Stroke::new(1.0, INK);
            w.expansion = 0.0;
        }
    });
}

/// Número con coma decimal.
pub fn decimal(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}").replace('.', ",");
    // Evita mostrar «-0,00».
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| matches!(c, '0' | ',')) => rest.to_owned(),
        _ => text.replace('-', "−"),
    }
}

/// Entero con los millares separados por un espacio fino.
pub fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(digit);
    }
    out
}

/// Lee un número escrito con coma o con punto.
pub fn parse(text: &str) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    text.replace(',', ".").replace('−', "-").parse().ok().filter(|n: &f64| n.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_and_read_in_spanish() {
        assert_eq!(decimal(1234.5, 2), "1234,50");
        assert_eq!(decimal(-0.001, 2), "0,00");
        assert_eq!(decimal(-2.5, 1), "−2,5");
        assert_eq!(thousands(1_234_567), "1\u{202F}234\u{202F}567");
        assert_eq!(thousands(12), "12");
        assert_eq!(parse(" −2,5 "), Some(-2.5));
        assert_eq!(parse("0.25"), Some(0.25));
        assert_eq!(parse("a"), None);
        assert_eq!(parse("inf"), None);
    }
}
