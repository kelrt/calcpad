//! The settings window.

use crate::config::{Config, ThemeChoice, FONT_SIZES};
use crate::engine::format::Separators;
use crate::plugins::Plugins;
use crate::theme::{parse_hex, to_hex, Theme};
use eframe::egui::{self, RichText};

/// Things typed into the window that aren't settings yet.
#[derive(Default)]
pub struct Draft {
    unit_name: String,
    unit_value: String,
}

#[allow(clippy::too_many_arguments)]
/// Returns true when the user asked to reload plugins.
pub fn show(
    ctx: &egui::Context,
    open: &mut bool,
    config: &mut Config,
    draft: &mut Draft,
    theme: &Theme,
    plugins: &Plugins,
    plugin_dir: &std::path::Path,
    unit_errors: &[String],
) -> bool {
    let mut reload = false;
    let window = egui::Window::new("Settings").open(open).collapsible(false).default_width(430.0).default_height(620.0).vscroll(true);
    window.show(ctx, |ui| {
        let title = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(text).strong().color(theme.accent));
        };
        title(ui, "Appearance");
        egui::Grid::new("appearance").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
            ui.label("Theme");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut config.theme, ThemeChoice::Dark, "Dark");
                ui.selectable_value(&mut config.theme, ThemeChoice::Light, "Light");
            });
            ui.end_row();
            ui.label("Font size");
            ui.add(egui::Slider::new(&mut config.font_size, FONT_SIZES).step_by(1.0));
            ui.end_row();
            ui.label("Font file");
            let hint = ".ttf or .otf path (optional)";
            ui.add(egui::TextEdit::singleline(&mut config.font_file).hint_text(hint).desired_width(230.0));
            ui.end_row();
            let colors = &mut config.colors;
            for (label, value, current) in [
                ("Accent colour", &mut colors.accent, theme.accent),
                ("Text colour", &mut colors.text, theme.text),
                ("Background colour", &mut colors.background, theme.background),
            ] {
                ui.label(label);
                ui.horizontal(|ui| {
                    let mut c = value.as_deref().and_then(parse_hex).unwrap_or(current);
                    if ui.color_edit_button_srgba(&mut c).changed() {
                        *value = Some(to_hex(c));
                    }
                    if value.is_some() && ui.small_button("Reset").clicked() {
                        *value = None;
                    }
                });
                ui.end_row();
            }
            ui.label("Window");
            ui.checkbox(&mut config.always_on_top, "Always on top")
                .on_hover_text("Tiling compositors such as sway ignore this; see the README for a sway rule.");
            ui.end_row();
        });

        title(ui, "Numbers");
        egui::Grid::new("numbers").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
            ui.label("Decimals");
            ui.add(egui::Slider::new(&mut config.numbers.precision, 0..=15));
            ui.end_row();
            ui.label("Results look like");
            ui.horizontal(|ui| {
                for (value, text) in [
                    (Separators::Comma, "1,234.5"),
                    (Separators::Space, "1 234.5"),
                    (Separators::Dot, "1.234,5"),
                    (Separators::None, "1234.5"),
                ] {
                    ui.selectable_value(&mut config.numbers.separators, value, text);
                }
            });
            ui.end_row();
            ui.label("Clock");
            ui.checkbox(&mut config.numbers.clock_24h, "24-hour");
            ui.end_row();
            ui.label("Currency");
            ui.checkbox(&mut config.fetch_rates, "Download exchange rates");
            ui.end_row();
        });

        title(ui, "Custom units");
        let mut remove = None;
        egui::Grid::new("units").num_columns(3).show(ui, |ui| {
            for (name, value) in &mut config.units {
                ui.label(name);
                ui.add_sized([200.0, 22.0], egui::TextEdit::singleline(value));
                if ui.small_button("Remove").clicked() {
                    remove = Some(name.clone());
                }
                ui.end_row();
            }
            ui.add_sized([100.0, 22.0], egui::TextEdit::singleline(&mut draft.unit_name).hint_text("sprint"));
            ui.add_sized([200.0, 22.0], egui::TextEdit::singleline(&mut draft.unit_value).hint_text("2 weeks"));
            let ready = !draft.unit_name.trim().is_empty() && !draft.unit_value.trim().is_empty();
            if ui.add_enabled(ready, egui::Button::new("Add").small()).clicked() {
                let name = std::mem::take(&mut draft.unit_name).trim().to_string();
                config.units.insert(name, std::mem::take(&mut draft.unit_value).trim().to_string());
            }
            ui.end_row();
        });
        if let Some(name) = remove {
            config.units.remove(&name);
        }
        for e in unit_errors {
            ui.label(RichText::new(e).color(theme.warning));
        }

        title(ui, "Plugins");
        ui.label(RichText::new(format!("Rhai scripts in {}", plugin_dir.display())).small().color(theme.muted));
        if plugins.list.is_empty() {
            ui.label("No plugins yet.");
        }
        for p in &plugins.list {
            let mut enabled = p.enabled;
            if ui.checkbox(&mut enabled, &p.name).changed() {
                config.disabled_plugins.retain(|n| *n != p.name);
                if !enabled {
                    config.disabled_plugins.push(p.name.clone());
                }
            }
            match &p.status {
                Ok(names) => {
                    let names: Vec<_> = names.iter().map(|n| format!("{n}()")).collect();
                    ui.label(RichText::new(names.join("  ")).small().color(theme.muted))
                }
                Err(e) => ui.label(RichText::new(e).small().color(theme.warning)),
            };
        }
        reload = ui.button("Reload plugins").clicked();

        title(ui, "Shortcuts");
        egui::Grid::new("shortcuts").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
            for (keys, what) in crate::app::SHORTCUTS {
                ui.label(RichText::new(*keys).monospace().color(theme.muted));
                ui.label(*what);
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Place names from GeoNames (CC BY 4.0). Rates from fawazahmed0/currency-api.").small().color(theme.muted));
    });
    reload
}
