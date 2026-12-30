//! Calcpad's own dark and light colour schemes.

use crate::config::{Config, ThemeChoice};
use eframe::egui::{self, Color32, FontFamily, FontId, Rounding, Stroke};

#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    pub background: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub number: Color32,
    pub unit: Color32,
    pub variable: Color32,
    pub function: Color32,
    pub heading: Color32,
    pub warning: Color32,
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().strip_prefix('#').filter(|s| s.len() == 6 && s.is_ascii())?;
    let n = u32::from_str_radix(s, 16).ok()?;
    Some(hex(n))
}

pub fn to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

const fn hex(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

impl Theme {
    pub fn new(config: &Config) -> Theme {
        let mut t = match config.theme {
            ThemeChoice::Dark => Theme {
                dark: true,
                background: hex(0x1d2021),
                panel: hex(0x171a1b),
                raised: hex(0x2a2f30),
                text: hex(0xd9dcd6),
                muted: hex(0x7d8783),
                accent: hex(0x7ccba2),
                number: hex(0xe6e3d3),
                unit: hex(0xe0a370),
                variable: hex(0x86b6d9),
                function: hex(0xc79fd6),
                heading: hex(0xf0c674),
                warning: hex(0xe58a7b),
            },
            ThemeChoice::Light => Theme {
                dark: false,
                background: hex(0xfaf9f5),
                panel: hex(0xf0eee7),
                raised: hex(0xe2dfd5),
                text: hex(0x2c3130),
                muted: hex(0x6d7571),
                accent: hex(0x1d7a4f),
                number: hex(0x3a3a30),
                unit: hex(0xa3571a),
                variable: hex(0x22638f),
                function: hex(0x7d4592),
                heading: hex(0x8a6100),
                warning: hex(0xb23a2a),
            },
        };
        let custom = |s: &Option<String>| s.as_deref().and_then(parse_hex);
        if let Some(c) = custom(&config.colors.accent) {
            t.accent = c;
        }
        if let Some(c) = custom(&config.colors.text) {
            t.text = c;
            t.number = c;
        }
        if let Some(c) = custom(&config.colors.background) {
            t.background = c;
        }
        t
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = Some(self.text);
        v.panel_fill = self.background;
        v.window_fill = self.panel;
        v.extreme_bg_color = self.background;
        v.window_stroke = Stroke::new(1.0_f32, self.raised);
        v.window_rounding = Rounding::same(10.0);
        v.menu_rounding = Rounding::same(8.0);
        v.selection.bg_fill = self.accent.gamma_multiply(0.3);
        v.selection.stroke = Stroke::new(1.0_f32, self.accent);
        v.text_cursor = Stroke::new(2.0_f32, self.accent);
        v.hyperlink_color = self.accent;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.rounding = Rounding::same(6.0);
            w.weak_bg_fill = self.raised;
            w.bg_fill = self.raised;
            w.bg_stroke = Stroke::NONE;
        }
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.muted);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.raised);
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(11.5));
            s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
            s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        });
    }
}

/// Uses the font file from the settings for the editor. Returns what went wrong, if anything.
pub fn load_font(ctx: &egui::Context, path: &str) -> Option<String> {
    let mut fonts = egui::FontDefinitions::default();
    let mut problem = None;
    if !path.is_empty() {
        let is_font = |b: &Vec<u8>| [&b"\0\x01\0\0"[..], b"OTTO", b"true", b"ttcf"].iter().any(|m| b.starts_with(m));
        match std::fs::read(path) {
            Ok(bytes) if is_font(&bytes) => {
                fonts.font_data.insert("custom".into(), egui::FontData::from_owned(bytes));
                fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "custom".into());
            }
            Ok(_) => problem = Some(format!("{path} is not a TrueType or OpenType font")),
            Err(e) => problem = Some(format!("Can't open font {path}: {e}")),
        }
    }
    ctx.set_fonts(fonts);
    problem
}

pub fn editor_font(config: &Config) -> FontId {
    FontId::monospace(config.font_size)
}
