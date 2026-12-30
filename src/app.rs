//! The window: sheet list, editor with results, status bar.

use crate::config::Config;
use crate::editor::{self, Completion};
use crate::engine::{Context, Document};
use crate::plugins::Plugins;
use crate::rates::{self, Rates, Update};
use crate::settings;
use crate::sheets::Sheets;
use crate::storage::Dirs;
use crate::theme::{self, Theme};
use eframe::egui::{self, text::CCursor, text::CCursorRange, Align2, Key, Modifiers, RichText, Sense, ViewportCommand};
use jiff::ZonedDateTime;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+N", "New sheet"),
    ("Ctrl+PgUp / PgDn", "Previous / next sheet"),
    ("F2", "Rename sheet"),
    ("Ctrl+Enter", "Copy the result of this line"),
    ("Tab", "Accept suggestion"),
    ("Ctrl+B", "Show or hide the sheet list"),
    ("Ctrl+Plus / Minus / 0", "Text size"),
    ("Ctrl+,", "Settings"),
    ("Ctrl+Q", "Quit"),
];

const SAVE_DELAY: Duration = Duration::from_millis(500);

pub struct App {
    dirs: Dirs,
    sheets: Sheets,
    config: Config,
    saved_config: Config,
    theme: Theme,
    ctx: Context,
    doc: Document,
    rates: Option<Rates>,
    rates_error: Option<String>,
    updates: Option<Receiver<Update>>,
    unit_errors: Vec<String>,
    /// Shown in the status bar until dismissed.
    problem: Option<String>,
    changed_at: Option<Instant>,
    completion: Option<Completion>,
    copied: Option<(usize, Instant)>,
    cursor_line: usize,
    renaming: Option<(usize, String)>,
    deleting: Option<usize>,
    settings_open: bool,
    draft: settings::Draft,
    focus_editor: bool,
}

impl App {
    pub fn new(egui: &egui::Context, dirs: Dirs) -> Self {
        let (config, config_error) = Config::load(&dirs.config);
        let (sheets, sheet_error) = Sheets::load(&dirs.data);
        let rates = rates::load_cached(&dirs.cache);
        let theme = Theme::new(&config);
        theme.apply(egui);
        // Ctrl+Plus changes the text size setting instead of scaling the whole window.
        egui.options_mut(|o| o.zoom_with_keyboard = false);
        let font_error = theme::load_font(egui, &config.font_file);
        let ctx = Context::new(ZonedDateTime::now());
        let doc = Document::evaluate("", &ctx);
        let mut app = App {
            dirs,
            sheets,
            saved_config: config.clone(),
            theme,
            ctx,
            doc,
            rates,
            rates_error: None,
            updates: None,
            unit_errors: Vec::new(),
            problem: config_error.or(sheet_error).or(font_error),
            changed_at: None,
            completion: None,
            copied: None,
            cursor_line: 0,
            renaming: None,
            deleting: None,
            settings_open: false,
            draft: Default::default(),
            focus_editor: true,
            config,
        };
        if app.config.always_on_top {
            app.set_on_top(egui);
        }
        app.start_rates(egui);
        app.load_plugins();
        app.rebuild_units();
        app
    }

    fn set_on_top(&self, ctx: &egui::Context) {
        let level = if self.config.always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
    }

    fn start_rates(&mut self, ctx: &egui::Context) {
        self.updates = self.config.fetch_rates.then(|| {
            let ctx = ctx.clone();
            let fetched = self.rates.as_ref().map_or(0, |r| r.fetched);
            rates::spawn(self.dirs.cache.clone(), fetched, move || ctx.request_repaint())
        });
    }

    fn load_plugins(&mut self) {
        let dir = self.dirs.plugins();
        self.ctx.plugins = Some(Rc::new(Plugins::load(&dir, &self.config.disabled_plugins)));
    }

    /// Call after rates, plugins or custom units change.
    fn rebuild_units(&mut self) {
        self.ctx.units.rates = self.rates.as_ref().map(|r| r.usd.clone());
        self.unit_errors = self.ctx.set_custom_units(&self.config.units);
        self.evaluate();
    }

    fn evaluate(&mut self) {
        self.ctx.now = ZonedDateTime::now();
        self.doc = Document::evaluate(&self.sheets.current().text, &self.ctx);
    }

    fn save(&mut self) {
        self.changed_at = None;
        if let Err(e) = self.sheets.save() {
            self.problem = Some(e);
        }
    }

    fn select(&mut self, i: usize) {
        self.sheets.active = i;
        self.completion = None;
        self.copied = None;
        self.focus_editor = true;
        self.save();
        self.evaluate();
    }

    fn new_sheet(&mut self) {
        let title = (1..)
            .map(|n| format!("Sheet {n}"))
            .find(|t| !self.sheets.list.iter().any(|s| s.title == *t))
            .unwrap_or_default();
        self.sheets.add(&title, "");
        self.select(self.sheets.active);
    }

    fn copy_line(&mut self, ctx: &egui::Context, line: usize) {
        if let Some(Some(Ok(v))) = self.doc.lines.get(line).map(|l| &l.result) {
            ctx.copy_text(self.config.numbers.value(v));
            self.copied = Some((line, Instant::now()));
            ctx.request_repaint_after(Duration::from_millis(1200));
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        let ctrl = Modifiers::COMMAND;
        if pressed(ctrl, Key::Q) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if pressed(ctrl, Key::N) {
            self.new_sheet();
        }
        if pressed(ctrl, Key::B) {
            self.config.show_sidebar = !self.config.show_sidebar;
        }
        if pressed(ctrl, Key::Comma) {
            self.settings_open = !self.settings_open;
        }
        if pressed(ctrl, Key::Enter) {
            self.copy_line(ctx, self.cursor_line);
        }
        if pressed(Modifiers::NONE, Key::F2) {
            self.config.show_sidebar = true;
            self.renaming = Some((self.sheets.active, self.sheets.current().title.clone()));
        }
        let count = self.sheets.list.len();
        if pressed(ctrl, Key::PageDown) {
            self.select((self.sheets.active + 1) % count);
        }
        if pressed(ctrl, Key::PageUp) {
            self.select((self.sheets.active + count - 1) % count);
        }
        let zoom = f32::from(pressed(ctrl, Key::Plus) || pressed(ctrl, Key::Equals)) - f32::from(pressed(ctrl, Key::Minus));
        let sizes = crate::config::FONT_SIZES;
        self.config.font_size = (self.config.font_size + zoom).clamp(*sizes.start(), *sizes.end());
        if pressed(ctrl, Key::Num0) {
            self.config.font_size = Config::default().font_size;
        }
        if self.settings_open && pressed(Modifiers::NONE, Key::Escape) {
            self.settings_open = false;
        }
    }

    /// Applies and stores whatever the settings window or a shortcut changed.
    fn sync_config(&mut self, ctx: &egui::Context) {
        // Wait until a slider or colour picker is released.
        if self.config == self.saved_config || ctx.input(|i| i.pointer.any_down()) {
            self.theme = Theme::new(&self.config);
            return;
        }
        let old = std::mem::replace(&mut self.saved_config, self.config.clone());
        self.theme = Theme::new(&self.config);
        self.theme.apply(ctx);
        if old.font_file != self.config.font_file {
            if let Some(e) = theme::load_font(ctx, &self.config.font_file) {
                self.problem = Some(e);
            }
        }
        if old.always_on_top != self.config.always_on_top {
            self.set_on_top(ctx);
        }
        if old.fetch_rates != self.config.fetch_rates {
            self.start_rates(ctx);
        }
        if old.disabled_plugins != self.config.disabled_plugins {
            self.load_plugins();
            self.evaluate();
        }
        if old.units != self.config.units {
            self.rebuild_units();
        }
        if let Err(e) = self.config.save(&self.dirs.config) {
            self.problem = Some(e);
        }
        ctx.request_repaint();
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::none().fill(self.theme.panel).inner_margin(10.0);
        let panel = egui::SidePanel::left("sheets").frame(frame).default_width(170.0).width_range(120.0..=320.0);
        panel.show_animated(ctx, self.config.show_sidebar, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Sheets").strong().color(self.theme.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("+").on_hover_text("New sheet (Ctrl+N)").clicked() {
                        self.new_sheet();
                    }
                });
            });
            ui.add_space(4.0);
            let mut select = None;
            let mut swap = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for i in 0..self.sheets.list.len() {
                    if let Some((_, name)) = self.renaming.as_mut().filter(|r| r.0 == i) {
                        let r = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                        if r.lost_focus() {
                            let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
                            if !name.trim().is_empty() && !cancelled {
                                self.sheets.list[i].title = name.trim().to_string();
                            }
                            self.renaming = None;
                            self.focus_editor = true;
                            self.changed_at = Some(Instant::now());
                        } else if !r.has_focus() {
                            r.request_focus();
                        }
                        continue;
                    }
                    let active = i == self.sheets.active;
                    let title = RichText::new(&self.sheets.list[i].title);
                    let title = if active { title.color(self.theme.accent) } else { title };
                    let button = egui::Button::new(title)
                        .fill(if active { self.theme.raised } else { egui::Color32::TRANSPARENT })
                        .wrap(false)
                        .min_size(egui::vec2(ui.available_width(), 28.0));
                    let r = ui.add(button);
                    if r.clicked() {
                        select = Some(i);
                    }
                    if r.double_clicked() {
                        self.renaming = Some((i, self.sheets.list[i].title.clone()));
                    }
                    r.context_menu(|ui| {
                        if ui.button("Rename").clicked() {
                            self.renaming = Some((i, self.sheets.list[i].title.clone()));
                            ui.close_menu();
                        }
                        if ui.add_enabled(i > 0, egui::Button::new("Move up")).clicked() {
                            swap = Some((i, i - 1));
                            ui.close_menu();
                        }
                        if ui.add_enabled(i + 1 < self.sheets.list.len(), egui::Button::new("Move down")).clicked() {
                            swap = Some((i, i + 1));
                            ui.close_menu();
                        }
                        if ui.button(RichText::new("Delete…").color(self.theme.warning)).clicked() {
                            self.deleting = Some(i);
                            ui.close_menu();
                        }
                    });
                }
            });
            if let Some((a, b)) = swap {
                self.sheets.swap(a, b);
                self.save();
            }
            if let Some(i) = select {
                self.select(i);
            }
        });
    }

    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(i) = self.deleting.filter(|i| *i < self.sheets.list.len()) else { return };
        let window = egui::Window::new("Delete sheet?").collapsible(false).resizable(false);
        window.anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(format!("“{}” will be moved to the trash folder next to your sheets.", self.sheets.list[i].title));
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Delete").color(self.theme.warning)).clicked() {
                    self.deleting = None;
                    if let Err(e) = self.sheets.delete(i) {
                        self.problem = Some(e);
                    }
                    self.select(self.sheets.active);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.deleting = None;
                }
            });
        });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::none().fill(self.theme.panel).inner_margin(egui::Margin::symmetric(12.0, 5.0));
        egui::TopBottomPanel::bottom("status").frame(frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(p) = self.problem.clone() {
                    if ui.small_button("Dismiss").clicked() {
                        self.problem = None;
                    }
                    ui.label(RichText::new(p).small().color(self.theme.warning));
                    return;
                }
                let text = match (&self.rates, self.rates_error.is_some(), self.config.fetch_rates) {
                    (Some(r), false, _) => format!("Exchange rates from {}", r.date),
                    (Some(r), true, _) => format!("Offline, using exchange rates from {}", r.date),
                    (None, true, _) => "No exchange rates: download failed, will retry".into(),
                    (None, false, true) => "Downloading exchange rates…".into(),
                    (None, false, false) => "Exchange rates are off".into(),
                };
                let label = ui.label(RichText::new(text).small().color(self.theme.muted));
                if let Some(e) = &self.rates_error {
                    label.on_hover_text(e);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Settings").clicked() {
                        self.settings_open = !self.settings_open;
                    }
                });
            });
        });
    }

    fn editor(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::none().fill(self.theme.background).inner_margin(egui::Margin::symmetric(18.0, 14.0));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let id = egui::Id::new(("editor", &self.sheets.current().file));
            self.completion_keys(ctx, id);
            egui::ScrollArea::vertical().id_source(id).auto_shrink([false; 2]).show(ui, |ui| {
                self.editor_and_results(ui, id);
            });
        });
    }

    /// Tab, arrows and Escape act on the suggestion list while it is open.
    fn completion_keys(&mut self, ctx: &egui::Context, id: egui::Id) {
        let Some(c) = &mut self.completion else { return };
        if !ctx.memory(|m| m.has_focus(id)) {
            return;
        }
        let pressed = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if pressed(Key::ArrowDown) {
            c.selected = (c.selected + 1) % c.items.len();
        }
        if pressed(Key::ArrowUp) {
            c.selected = (c.selected + c.items.len() - 1) % c.items.len();
        }
        if pressed(Key::Escape) {
            self.completion = None;
        } else if pressed(Key::Tab) {
            let choice = c.selected;
            self.accept(ctx, id, choice);
        }
    }

    fn accept(&mut self, ctx: &egui::Context, id: egui::Id, choice: usize) {
        let Some(c) = self.completion.take() else { return };
        let cursor = editor::accept(&mut self.sheets.current_mut().text, &c, choice);
        if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
            state.store(ctx, id);
        }
        self.text_changed(ctx);
        self.focus_editor = true;
    }

    fn text_changed(&mut self, ctx: &egui::Context) {
        self.sheets.current_mut().dirty = true;
        self.changed_at = Some(Instant::now());
        self.copied = None;
        self.evaluate();
        ctx.request_repaint_after(SAVE_DELAY);
    }

    fn editor_and_results(&mut self, ui: &mut egui::Ui, id: egui::Id) {
        let ctx = ui.ctx().clone();
        let font = theme::editor_font(&self.config);
        let area = ui.available_rect_before_wrap();
        let width = (area.width() * 0.55).max(120.0);
        let height = ui.clip_rect().height();

        // Split borrows: the layouter reads everything except the text being edited.
        let (vars, engine, theme) = (&self.doc.vars, &self.ctx, &self.theme);
        let mut layouter = |ui: &egui::Ui, text: &str, wrap: f32| {
            let job = editor::layout(text, vars, engine, theme, &font, wrap);
            ui.fonts(|f| f.layout_job(job))
        };
        let text = &mut self.sheets.list[self.sheets.active].text;
        let output = egui::TextEdit::multiline(text)
            .id(id)
            .font(font.clone())
            .frame(false)
            .margin(egui::vec2(0.0, 0.0))
            .desired_width(width)
            .min_size(egui::vec2(width, height))
            .lock_focus(true)
            .layouter(&mut layouter)
            .show(ui);

        if self.focus_editor {
            self.focus_editor = false;
            output.response.request_focus();
        }
        let cursor = output.cursor_range.map(|r| r.primary);
        if output.response.changed() {
            self.text_changed(&ctx);
            let (text, vars) = (&self.sheets.current().text, &self.doc.vars);
            self.completion = cursor.and_then(|c| editor::complete(text, c.ccursor.index, vars, &self.ctx));
        } else if self.completion.as_ref().is_some_and(|c| cursor.map(|k| k.ccursor.index) != Some(c.end)) {
            self.completion = None;
        }
        if let Some(c) = cursor {
            self.cursor_line = c.pcursor.paragraph;
            if self.completion.is_some() {
                let at = output.galley.pos_from_cursor(&c).translate(output.galley_pos.to_vec2());
                self.completion_popup(&ctx, id, at.left_bottom() + egui::vec2(0.0, 4.0));
            }
        }

        // One result per line, level with the first row of that line even when it wraps.
        let left = area.left() + width + 16.0;
        let mut line = 0;
        let mut first_row = true;
        let mut copy = None;
        for row in &output.galley.rows {
            if first_row {
                let y = row.rect.translate(output.galley_pos.to_vec2()).y_range();
                let rect = egui::Rect::from_x_y_ranges(left..=area.right(), y);
                if ui.is_rect_visible(rect) && self.result(ui, rect, line, &font) {
                    copy = Some(line);
                }
            }
            first_row = row.ends_with_newline;
            line += usize::from(row.ends_with_newline);
        }
        if let Some(line) = copy {
            self.copy_line(&ctx, line);
            self.focus_editor = true;
        }
    }

    /// Draws one result; true when it was clicked.
    fn result(&self, ui: &mut egui::Ui, rect: egui::Rect, line: usize, font: &egui::FontId) -> bool {
        let Some(Some(result)) = self.doc.lines.get(line).map(|l| &l.result) else { return false };
        let just_copied = self.copied.is_some_and(|(l, at)| l == line && at.elapsed() < Duration::from_millis(1100));
        let (text, color, size) = match result {
            _ if just_copied => ("Copied".to_string(), self.theme.muted, font.size),
            Ok(v) => (self.config.numbers.value(v), self.theme.accent, font.size),
            // The line being typed is usually unfinished, so its errors stay faint.
            Err(e) => (e.clone(), self.theme.muted.gamma_multiply(if line == self.cursor_line { 0.5 } else { 1.0 }), font.size * 0.8),
        };
        let font = egui::FontId::new(size, font.family.clone());
        let format = editor::text_format(font, self.config.font_size, color);
        let mut job = egui::text::LayoutJob::single_section(text.clone(), format);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width());
        let galley = ui.fonts(|f| f.layout_job(job));
        let elided = galley.elided;
        let response = ui.interact(rect, ui.id().with(("result", line)), Sense::click());
        let copyable = result.is_ok();
        if copyable && response.hovered() {
            ui.painter().rect_filled(rect.expand2(egui::vec2(6.0, 0.0)), 5.0, self.theme.raised);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let pos = Align2::RIGHT_TOP.align_size_within_rect(galley.size(), rect).min;
        ui.painter().galley(pos, galley, color);
        let clicked = response.clicked();
        if elided {
            response.on_hover_text(text);
        }
        clicked && copyable
    }

    fn completion_popup(&mut self, ctx: &egui::Context, id: egui::Id, pos: egui::Pos2) {
        let Some(c) = &self.completion else { return };
        let mut chosen = None;
        egui::Area::new(id.with("complete")).order(egui::Order::Foreground).fixed_pos(pos).constrain(true).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(150.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                for (i, item) in c.items.iter().enumerate() {
                    let text = RichText::new(item).monospace();
                    if ui.selectable_label(i == c.selected, text).clicked() {
                        chosen = Some(i);
                    }
                }
            });
        });
        if let Some(i) = chosen {
            self.accept(ctx, id, i);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save();
    }
}

impl App {
    fn frame(&mut self, ctx: &egui::Context) {
        while let Some(update) = self.updates.as_ref().and_then(|u| u.try_recv().ok()) {
            match update {
                Update::Rates(r) => {
                    self.rates = Some(r);
                    self.rates_error = None;
                    self.rebuild_units();
                }
                Update::Failed(e) => self.rates_error = Some(e),
            }
        }
        // Results that mention the time are refreshed once a minute; otherwise the app sleeps.
        if self.doc.uses_clock {
            let now = ZonedDateTime::now();
            if (now.date(), now.hour(), now.minute()) != (self.ctx.now.date(), self.ctx.now.hour(), self.ctx.now.minute()) {
                self.evaluate();
            }
            ctx.request_repaint_after(Duration::from_secs(61 - now.second().clamp(0, 59) as u64));
        }

        self.shortcuts(ctx);
        self.status_bar(ctx);
        self.sidebar(ctx);
        self.editor(ctx);
        self.delete_dialog(ctx);
        if let Some(plugins) = self.ctx.plugins.clone().filter(|_| self.settings_open) {
            let (config, draft) = (&mut self.config, &mut self.draft);
            let (open, dir) = (&mut self.settings_open, self.dirs.plugins());
            if settings::show(ctx, open, config, draft, &self.theme, &plugins, &dir, &self.unit_errors) {
                self.load_plugins();
                self.evaluate();
            }
        }
        self.sync_config(ctx);

        if let Some(at) = self.changed_at {
            match SAVE_DELAY.checked_sub(at.elapsed()) {
                Some(rest) if !rest.is_zero() => ctx.request_repaint_after(rest),
                _ => self.save(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput};

    struct Harness {
        ctx: egui::Context,
        app: App,
        root: std::path::PathBuf,
        time: f64,
    }

    impl Harness {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("calcpad-app-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let dirs = Dirs { data: root.join("data"), config: root.join("config"), cache: root.join("cache") };
            // No network in tests.
            Config { fetch_rates: false, ..Default::default() }.save(&dirs.config).unwrap();
            let ctx = egui::Context::default();
            let app = App::new(&ctx, dirs);
            let mut h = Harness { ctx, app, root, time: 0.0 };
            h.app.new_sheet();
            h.run(vec![]);
            h.run(vec![]);
            h
        }

        fn run(&mut self, events: Vec<Event>) -> egui::FullOutput {
            self.time += 0.05;
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0)));
            let input = RawInput { events, screen_rect, time: Some(self.time), focused: true, ..Default::default() };
            let ctx = self.ctx.clone();
            ctx.run(input, |ctx| self.app.frame(ctx))
        }

        fn key(&mut self, modifiers: Modifiers, key: Key) -> egui::FullOutput {
            let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            let out = self.run(vec![event(true)]);
            self.run(vec![event(false)]);
            out
        }

        fn text(&self) -> &str {
            &self.app.sheets.current().text
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn type_complete_copy_and_save() {
        let mut h = Harness::new("type");
        h.run(vec![Event::Text("price = 20".into())]);
        h.key(Modifiers::NONE, Key::Enter);
        h.run(vec![Event::Text("3 * pri".into())]);
        assert!(h.app.completion.is_some());
        h.key(Modifiers::NONE, Key::Tab);
        h.run(vec![Event::Text(" + 1".into())]);
        assert_eq!(h.text(), "price = 20\n3 * price + 1");
        let out = h.key(Modifiers::COMMAND, Key::Enter);
        assert_eq!(out.platform_output.copied_text, "61");
        assert_eq!(h.text(), "price = 20\n3 * price + 1", "copying must not edit the sheet");

        std::thread::sleep(SAVE_DELAY);
        h.run(vec![]);
        let (saved, _) = Sheets::load(&h.root.join("data"));
        assert_eq!(saved.current().text, h.text());
    }

    #[test]
    fn click_result_to_copy() {
        let mut h = Harness::new("click");
        h.run(vec![Event::Text("6 * 7".into())]);
        let pos = egui::pos2(860.0, 26.0);
        h.run(vec![Event::PointerMoved(pos)]);
        let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.run(vec![button(true)]);
        let out = h.run(vec![button(false)]);
        assert_eq!(out.platform_output.copied_text, "42");
    }

    #[test]
    fn switching_sheets_and_settings() {
        let mut h = Harness::new("switch");
        h.run(vec![Event::Text("1 + 1".into())]);
        h.key(Modifiers::COMMAND, Key::PageUp);
        assert_eq!(h.app.sheets.current().title, "Welcome");
        h.key(Modifiers::COMMAND, Key::PageDown);
        assert_eq!(h.text(), "1 + 1");
        h.key(Modifiers::COMMAND, Key::Equals);
        h.key(Modifiers::COMMAND, Key::Comma);
        h.run(vec![]);
        assert!(h.app.settings_open);
        let (saved, error) = Config::load(&h.root.join("config"));
        assert_eq!((saved.font_size, error), (17.0, None));
        // A sheet with awkward content must draw without panicking.
        h.app.sheets.current_mut().text = format!("é°\n{}\n\n# x\n10 ** 2\n$5 in", "1 + ".repeat(300));
        h.app.evaluate();
        h.run(vec![]);
    }
}
