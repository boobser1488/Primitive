//! **The drawing**: a [`Panel`] with egui, and clicks turned into the
//! panel's own methods. No rule is decided here -- see `panel` for why --
//! so this file is layout, colour and wiring, and a test draws it headless
//! (`tests::every_page_draws`) to know it does not panic.

use eframe::egui::{
    self, text::LayoutJob, Align2, Color32, FontId, Key, RichText, Sense, Stroke, TextFormat, Vec2,
};
use primitive_server::admin::{Kind, Level};
use primitive_server::settings::FieldKind;

use crate::panel::files::{highlight, Language, Token};
use crate::panel::players::{why_not_op, Action};
use crate::panel::stats::Series;
use crate::panel::{Panel, Tab};
use crate::source::Source;

/// The look: dark, and a little larger than egui's default -- a panel that
/// sits on a server's screen is read from further away than an editor.
pub fn style(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::dark());
    ctx.style_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size *= 1.08;
        }
    });
}

/// A log line's colour: the terminal's (`admin::colour_of`), as egui colours.
pub fn colour(level: Level, kind: Kind) -> Color32 {
    match primitive_server::admin::colour_of(level, kind) {
        Some("31") => Color32::from_rgb(240, 96, 96),
        Some("33") => Color32::from_rgb(232, 200, 90),
        Some("32") => Color32::from_rgb(110, 205, 120),
        Some("36") => Color32::from_rgb(100, 200, 220),
        Some("35") => Color32::from_rgb(205, 140, 230),
        _ => match kind {
            Kind::Stats => Color32::from_gray(140),
            _ => Color32::from_gray(210),
        },
    }
}

fn status(ui: &mut egui::Ui, message: &Option<(bool, String)>) {
    if let Some((ok, text)) = message {
        let colour = if *ok { Color32::from_rgb(110, 205, 120) } else { Color32::from_rgb(240, 96, 96) };
        ui.label(RichText::new(text).color(colour));
    }
}

fn answers(ui: &mut egui::Ui, said: &[String]) {
    for line in said.iter().rev().take(4) {
        ui.label(RichText::new(line).color(Color32::from_gray(170)).small());
    }
}

pub fn draw(ctx: &egui::Context, panel: &mut Panel, src: &dyn Source) {
    egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("ServerGui+  {}", src.server_name())).strong());
            ui.separator();
            for tab in Tab::ALL {
                ui.selectable_value(&mut panel.tab, tab, tab.name());
            }
        });
    });
    egui::TopBottomPanel::bottom("footer").show(ctx, |ui| {
        ui.horizontal(|ui| {
            let latest = panel.stats.latest().copied().unwrap_or_default();
            ui.label(format!(
                "{} online  |  {:.1} TPS  |  tick {:.2} / {:.0} ms  |  {} chunks",
                panel.players.rows.iter().filter(|r| r.online).count(),
                latest.tps,
                latest.tick_ms,
                latest.budget_ms,
                latest.chunks
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("local panel: operator rights, no network port").small().weak());
            });
        });
    });
    egui::CentralPanel::default().show(ctx, |ui| match panel.tab {
        Tab::Console => console(ui, panel, src),
        Tab::Settings => settings(ui, panel, src),
        Tab::Players => players(ui, panel, src),
        Tab::Statistics => statistics(ui, panel),
        Tab::Extensions => extensions(ui, panel, src),
        Tab::World => world(ui, panel, src),
        Tab::Editors => editors(ui, panel, src),
    });
}

// ------------------------------------------------------------- console

fn console(ui: &mut egui::Ui, panel: &mut Panel, src: &dyn Source) {
    let c = &mut panel.console;
    ui.horizontal_wrapped(|ui| {
        for kind in Kind::ALL {
            let mut on = c.shown.contains(&kind);
            let text = RichText::new(kind.name()).color(colour(Level::Info, kind));
            if ui.checkbox(&mut on, text).changed() {
                c.toggle_kind(kind);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("at least");
        egui::ComboBox::from_id_source("level")
            .selected_text(format!("{:?}", c.min_level))
            .show_ui(ui, |ui| {
                for level in [Level::Info, Level::Warn, Level::Error] {
                    ui.selectable_value(&mut c.min_level, level, format!("{level:?}"));
                }
            });
        ui.label("search");
        ui.add(egui::TextEdit::singleline(&mut c.search).desired_width(240.0));
        ui.checkbox(&mut c.follow, "follow");
        if c.missed > 0 {
            ui.label(RichText::new(format!("{} line(s) passed before they were read", c.missed)).weak());
        }
    });
    ui.separator();
    let input_height = 34.0;
    let visible: Vec<_> = c.visible().into_iter().cloned().collect();
    let row = ui.text_style_height(&egui::TextStyle::Monospace) + 2.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(ui.available_height() - input_height)
        .stick_to_bottom(c.follow)
        .show_rows(ui, row, visible.len(), |ui, range| {
            for line in &visible[range] {
                let secs = line.secs as u64;
                let text = format!("{:02}:{:02}:{:02}  {}", secs / 3600, secs / 60 % 60, secs % 60, line.text);
                ui.label(RichText::new(text).monospace().color(colour(line.level, line.kind)));
            }
        });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new(">").monospace());
        let input = ui.add(
            egui::TextEdit::singleline(&mut c.input)
                .id_source("console-input")
                .hint_text("a command, as typed into the server's terminal -- Tab completes, Up and Down walk back")
                .font(egui::TextStyle::Monospace)
                .lock_focus(true)
                .desired_width(ui.available_width() - 70.0),
        );
        let mut moved = false;
        if input.has_focus() {
            if ui.input(|i| i.key_pressed(Key::Tab)) {
                let names = panel.players.all_names();
                c.complete(&primitive_server::admin::command_words(), &names);
                moved = true;
            } else if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                c.history_back();
                moved = true;
            } else if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                c.history_forward();
                moved = true;
            }
        }
        let entered = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if entered || ui.button("Run").clicked() {
            c.submit(src);
            c.follow = true;
            input.request_focus();
        }
        if moved {
            // The text changed under the cursor: put it at the end, where
            // the next key goes.
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), input.id) {
                let end = egui::text::CCursor::new(c.input.chars().count());
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                state.store(ui.ctx(), input.id);
            }
        }
    });
}

// ------------------------------------------------------------- settings

fn settings(ui: &mut egui::Ui, panel: &mut Panel, src: &dyn Source) {
    let s = &mut panel.settings;
    ui.horizontal(|ui| {
        ui.label(format!("{}", s.path.display()));
        ui.label("filter");
        ui.add(egui::TextEdit::singleline(&mut s.search).desired_width(200.0));
        if ui.button("Read the file again").clicked() {
            s.reload(src);
        }
    });
    ui.label(
        RichText::new(
            "Apply: changes the running server now and the file.   Save: the file only -- the server reads it at its next start.",
        )
        .weak(),
    );
    status(ui, &s.message);
    ui.separator();
    let mut act: Option<(usize, bool)> = None;
    let mut revert = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("settings-grid").striped(true).num_columns(4).min_col_width(60.0).show(ui, |ui| {
            for i in s.visible() {
                let row = &mut s.rows[i];
                // A column as wide as a note reads, not as wide as the
                // shortest key: egui's grid sizes a column by its first
                // content, and a note wrapped at a key's width was a word
                // a line.
                ui.vertical(|ui| {
                    ui.set_width(380.0);
                    ui.label(RichText::new(row.field.key).monospace().strong());
                    ui.add(egui::Label::new(RichText::new(row.field.note).small().weak()).wrap(true));
                });
                ui.vertical(|ui| {
                    match row.field.kind {
                        FieldKind::Bool => {
                            let mut on = row.edit.trim() == "true";
                            if ui.checkbox(&mut on, "").changed() {
                                row.edit = on.to_string();
                            }
                        }
                        _ => {
                            ui.add(egui::TextEdit::singleline(&mut row.edit).desired_width(260.0).font(egui::TextStyle::Monospace));
                        }
                    }
                    if let Some(err) = &row.error {
                        ui.label(RichText::new(err).color(Color32::from_rgb(240, 96, 96)).small());
                    }
                });
                ui.vertical(|ui| {
                    if row.is_live() {
                        ui.label(RichText::new("live").color(Color32::from_rgb(110, 205, 120)).small());
                    } else {
                        ui.label(RichText::new("needs restart").weak().small());
                    }
                    if row.waits_for_restart() {
                        ui.label(RichText::new(format!("running: {}", row.running)).small().color(Color32::from_rgb(232, 200, 90)));
                    }
                });
                ui.horizontal(|ui| {
                    let edited = row.is_edited();
                    if row.is_live() {
                        if ui.add_enabled(edited, egui::Button::new("Apply")).clicked() {
                            act = Some((i, true));
                        }
                    } else if ui.add_enabled(edited, egui::Button::new("Save, needs restart")).clicked() {
                        act = Some((i, false));
                    }
                    if edited && ui.small_button("revert").clicked() {
                        revert = Some(i);
                    }
                });
                ui.end_row();
            }
        });
    });
    match act {
        Some((i, true)) => {
            let _ = s.apply(i, src);
        }
        Some((i, false)) => {
            let _ = s.save(i);
        }
        None => {}
    }
    if let Some(i) = revert {
        s.revert(i);
    }
}

// ------------------------------------------------------------- players

fn players(ui: &mut egui::Ui, panel: &mut Panel, src: &dyn Source) {
    let p = &mut panel.players;
    ui.horizontal(|ui| {
        ui.checkbox(&mut p.show_offline, "show everyone who has played");
        ui.label(format!("{} online, {} known", p.rows.iter().filter(|r| r.online).count(), p.rows.len()));
    });
    ui.separator();
    let mut picked = None;
    egui::ScrollArea::vertical().id_source("players").max_height(ui.available_height() * 0.5).auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("players-grid").striped(true).num_columns(8).show(ui, |ui| {
            for head in ["name", "uuid", "where", "health", "ping", "address", "rights", ""] {
                ui.label(RichText::new(head).strong());
            }
            ui.end_row();
            for row in p.shown() {
                let selected = p.selected.as_deref() == Some(row.username.as_str());
                let name = if row.online { RichText::new(&row.username).color(Color32::from_rgb(110, 205, 120)) } else { RichText::new(&row.username).weak() };
                if ui.selectable_label(selected, name).clicked() {
                    picked = Some(row.username.clone());
                }
                ui.label(RichText::new(&row.uuid[..row.uuid.len().min(13)]).monospace().small());
                ui.label(format!("{:.0} {:.0} {:.0}", row.position.0, row.position.1, row.position.2));
                ui.label(format!("{:.0}", row.health));
                ui.label(row.ping_ms.map_or("--".to_string(), |ms| format!("{ms} ms")));
                ui.label(row.address.clone().unwrap_or_else(|| "--".into()));
                let mut rights = Vec::new();
                if row.operator {
                    rights.push("operator");
                }
                if row.proven {
                    rights.push("proven");
                }
                if row.has_password {
                    rights.push("password");
                }
                if row.banned {
                    rights.push("BANNED");
                }
                ui.label(rights.join(", "));
                ui.label(if row.online { "online" } else { "" });
                ui.end_row();
            }
        });
    });
    if let Some(name) = picked {
        p.selected = Some(name);
        p.inventory = None;
    }
    ui.separator();
    let Some(row) = p.selected_row().cloned() else {
        ui.label(RichText::new("pick a player to act on them").weak());
        answers(ui, &p.answers);
        return;
    };
    ui.heading(&row.username);
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label("reason");
        ui.add(egui::TextEdit::singleline(&mut p.reason).desired_width(240.0));
        if ui.add_enabled(row.online, egui::Button::new("Kick")).clicked() {
            action = Some(Action::Kick);
        }
        if row.banned {
            if ui.button("Unban").clicked() {
                action = Some(Action::Unban);
            }
        } else if ui.button("Ban").clicked() {
            action = Some(Action::Ban);
        }
    });
    ui.horizontal(|ui| {
        if row.operator {
            if ui.button("Deop").clicked() {
                action = Some(Action::Deop);
            }
        } else {
            let why = why_not_op(&row);
            let button = ui.add_enabled(why.is_none(), egui::Button::new("Op"));
            if let Some(why) = &why {
                button.on_disabled_hover_text(why.clone());
                ui.label(RichText::new(why).small().color(Color32::from_rgb(232, 200, 90)));
            } else if button.clicked() {
                action = Some(Action::Op);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("other player");
        egui::ComboBox::from_id_source("send-to").selected_text(p.send_to.clone()).show_ui(ui, |ui| {
            for name in p.online_names() {
                if name != row.username {
                    ui.selectable_value(&mut p.send_to, name.clone(), name);
                }
            }
        });
        if ui.add_enabled(row.online, egui::Button::new("Teleport to them")).clicked() {
            action = Some(Action::SendTo);
        }
        if ui.add_enabled(row.online, egui::Button::new("Bring them here")).clicked() {
            action = Some(Action::Bring);
        }
        if ui.button("Inventory").clicked() {
            p.open_inventory(src);
        }
    });
    if let Some(action) = action {
        let _ = p.act(action, src);
    }
    answers(ui, &p.answers);
    if let Some((name, slots)) = &p.inventory {
        ui.separator();
        ui.label(RichText::new(format!("{name}'s pack, read-only, as it was when asked")).strong());
        egui::Grid::new("inventory").striped(true).show(ui, |ui| {
            for (i, slot) in slots.iter().enumerate() {
                ui.label(format!("#{:02} {} x{}{}", slot.slot, slot.name, slot.count, if slot.damage > 0 { format!(" (wear {})", slot.damage) } else { String::new() }));
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
        if slots.is_empty() {
            ui.label(RichText::new("empty").weak());
        }
    }
}

// ------------------------------------------------------------- statistics

fn graph(ui: &mut egui::Ui, title: &str, points: &[(f64, f32)], budget: Option<f32>, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, Color32::from_gray(28));
    let latest = points.last().map(|p| p.1);
    painter.text(
        rect.left_top() + Vec2::new(6.0, 4.0),
        Align2::LEFT_TOP,
        format!("{title}: {}", latest.map_or("--".to_string(), |v| format!("{v:.1}"))),
        FontId::proportional(12.0),
        Color32::from_gray(200),
    );
    if points.len() < 2 {
        painter.text(rect.center(), Align2::CENTER_CENTER, "gathering...", FontId::proportional(11.0), Color32::from_gray(120));
        return;
    }
    let max = points.iter().map(|p| p.1).fold(budget.unwrap_or(0.0), f32::max).max(1e-3) * 1.15;
    let (t0, t1) = (points[0].0, points[points.len() - 1].0.max(points[0].0 + 1e-3));
    let plot = rect.shrink2(Vec2::new(6.0, 20.0)).translate(Vec2::new(0.0, 8.0));
    let at = |t: f64, v: f32| {
        egui::pos2(
            plot.left() + ((t - t0) / (t1 - t0)) as f32 * plot.width(),
            plot.bottom() - (v / max) * plot.height(),
        )
    };
    if let Some(budget) = budget {
        let y = at(t0, budget).y;
        painter.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], Stroke::new(1.0_f32, Color32::from_rgb(232, 200, 90)));
    }
    let line: Vec<egui::Pos2> = points.iter().map(|&(t, v)| at(t, v)).collect();
    painter.add(egui::Shape::line(line, Stroke::new(1.6_f32, Color32::from_rgb(110, 170, 240))));
    painter.text(plot.right_top(), Align2::RIGHT_TOP, format!("{max:.0}"), FontId::proportional(10.0), Color32::from_gray(120));
}

fn statistics(ui: &mut egui::Ui, panel: &mut Panel) {
    let stats = &panel.stats;
    ui.label(RichText::new("one sample a second, the last ten minutes").weak());
    let budget = stats.latest().map(|p| p.budget_ms);
    let width = ((ui.available_width() - 16.0) / 3.0).max(200.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("graphs").spacing(Vec2::new(8.0, 8.0)).show(ui, |ui| {
            for (i, series) in Series::ALL.into_iter().enumerate() {
                let points = stats.series(series);
                let line = match series {
                    Series::TickMs => budget,
                    Series::Tps => stats.latest().map(|p| 1000.0 / p.budget_ms.max(1e-3)),
                    _ => None,
                };
                if series == Series::MemoryMb && points.is_empty() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 120.0), Sense::hover());
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "memory: not measured on this system", FontId::proportional(12.0), Color32::from_gray(140));
                } else {
                    graph(ui, series.name(), &points, line, Vec2::new(width, 120.0));
                }
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    });
}

// ------------------------------------------------------------- extensions

fn extensions(ui: &mut egui::Ui, panel: &mut Panel, src: &dyn Source) {
    let e = &mut panel.extensions;
    let mut reload = None;
    if let Some(list) = &e.list {
        ui.label(format!(
            "scripts {} | native mods {}",
            if list.scripts_supported { "supported" } else { "not in this build" },
            list.native_api.map_or("not in this build".to_string(), |(a, b)| format!("API {a}.{b}"))
        ));
        egui::Grid::new("extensions").striped(true).num_columns(5).show(ui, |ui| {
            for head in ["kind", "name", "version", "state", ""] {
                ui.label(RichText::new(head).strong());
            }
            ui.end_row();
            for item in &list.items {
                let script = matches!(item.kind, primitive_shared::protocol::ExtensionKind::Script);
                ui.label(if script { "plugin (Rhai)" } else { "native mod" });
                ui.label(RichText::new(&item.name).strong()).on_hover_text(&item.description);
                ui.label(&item.version);
                ui.label(if item.enabled {
                    RichText::new("running").color(Color32::from_rgb(110, 205, 120))
                } else {
                    RichText::new(if item.reason.is_empty() { "off".to_string() } else { item.reason.clone() }).color(Color32::from_rgb(232, 200, 90))
                });
                if script {
                    if ui.button("Reload").clicked() {
                        reload = Some(item.name.clone());
                    }
                } else {
                    ui.label(RichText::new("loaded for good").weak().small());
                }
                ui.end_row();
            }
            for m in &e.rust_mods {
                ui.label("Rust mod");
                ui.label(RichText::new(&m.name).strong());
                ui.label(&m.version);
                ui.label(format!("{} side", m.side));
                ui.label(RichText::new("loaded for good").weak().small());
                ui.end_row();
            }
        });
    } else {
        ui.label("reading...");
    }
    ui.label(RichText::new("A native or Rust mod is never unloaded (its code sits in the server's chains); a plugin's script is compiled again by Reload, its stored state kept.").small().weak());
    if let Some(name) = reload {
        e.reload(&name, src);
    }
    answers(ui, &e.answers.said);
}

// ------------------------------------------------------------- world

fn world(ui: &mut egui::Ui, panel: &mut Panel, src: &dyn Source) {
    let w = &mut panel.world;
    match src.world_dir() {
        None => {
            ui.label("this server saves nothing (world_dir is empty)");
            return;
        }
        Some(dir) => {
            ui.label(format!("world: {}   backups: {}", dir.display(), primitive_server::admin::backup_root(&dir).display()));
        }
    }
    ui.horizontal(|ui| {
        if ui.button("Save now").clicked() {
            w.save(src);
        }
        ui.separator();
        ui.label("backup name (empty: the date)");
        ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(200.0));
        if ui.button("Make a backup").clicked() {
            w.backup(src);
        }
    });
    ui.label(
        RichText::new(
            "A backup is the server's own save, then a copy of the folder while no other save can start. \
             Restoring replaces the world at the next start, never under the players; the world it replaces is kept as a backup.",
        )
        .small()
        .weak(),
    );
    answers(ui, &w.answers.said);
    ui.separator();
    let mut restore = None;
    egui::Grid::new("backups").striped(true).num_columns(4).show(ui, |ui| {
        for head in ["backup", "size", "made", ""] {
            ui.label(RichText::new(head).strong());
        }
        ui.end_row();
        for b in &w.backups {
            ui.label(RichText::new(&b.name).monospace());
            ui.label(format!("{:.1} MB", b.bytes as f64 / (1024.0 * 1024.0)));
            ui.label(age(b.made));
            if ui.button("Restore at next start").clicked() {
                restore = Some(b.name.clone());
            }
            ui.end_row();
        }
    });
    if w.backups.is_empty() {
        ui.label(RichText::new("no backups yet").weak());
    }
    if let Some(name) = restore {
        w.restore(&name, src);
    }
}

/// How long ago a backup was finished, in words: the date is in its name
/// already when nobody named it, and "two hours ago" is what is asked when
/// choosing one to go back to.
fn age(made: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let secs = now.saturating_sub(made);
    match secs {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86_400),
    }
}

// ------------------------------------------------------------- editors

fn token_colour(token: Token) -> Color32 {
    match token {
        Token::Plain => Color32::from_gray(215),
        Token::Comment => Color32::from_gray(120),
        Token::String => Color32::from_rgb(150, 205, 120),
        Token::Number => Color32::from_rgb(230, 170, 100),
        Token::Keyword => Color32::from_rgb(120, 170, 240),
        Token::Name => Color32::from_rgb(205, 140, 230),
    }
}

/// The source as coloured text for the editor.
pub fn layout_job(text: &str, language: Language) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (range, token) in highlight(text, language) {
        job.append(&text[range], 0.0, TextFormat::simple(FontId::monospace(13.0), token_colour(token)));
    }
    job
}

fn editors(ui: &mut egui::Ui, panel: &mut Panel, src: &dyn Source) {
    let e = &mut panel.editors;
    let mut open = None;
    egui::SidePanel::left("files").resizable(true).default_width(260.0).show_inside(ui, |ui| {
        ui.label(RichText::new("files").strong());
        for (i, file) in e.files.iter().enumerate() {
            if ui.selectable_label(e.open == Some(i), &file.label).clicked() {
                open = Some(i);
            }
        }
    });
    if let Some(i) = open {
        let _ = e.open(i);
    }
    let Some(i) = e.open else {
        ui.label(RichText::new("pick a file").weak());
        status(ui, &e.message);
        return;
    };
    let mut save = false;
    let mut reload = false;
    let mut revert = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(e.files[i].path.display().to_string()).monospace());
        if ui.add_enabled(e.is_dirty(), egui::Button::new("Save")).clicked() {
            save = true;
        }
        if ui.add_enabled(e.is_dirty(), egui::Button::new("Revert")).clicked() {
            revert = true;
        }
        if e.plugin().is_some() && ui.button("Reload the plugin").clicked() {
            reload = true;
        }
    });
    status(ui, &e.message);
    answers(ui, &e.answers.said);
    let language = e.language();
    let mut layouter = |ui: &egui::Ui, text: &str, wrap: f32| {
        let mut job = layout_job(text, language);
        job.wrap.max_width = wrap;
        ui.fonts(|f| f.layout_job(job))
    };
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut e.text)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(30)
                .layouter(&mut layouter),
        );
    });
    if save {
        let _ = e.save();
    }
    if revert {
        e.revert();
    }
    if reload {
        e.reload(src);
    }
}
