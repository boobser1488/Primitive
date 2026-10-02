//! The editor itself: what is shown, what is selected, what a click and a
//! drag do. No window here -- `main.rs` owns that -- so every gesture can
//! be played by a test exactly as a hand plays it.

use primitive::editor_api::preview::{self, Built, Shot};
use primitive::editor_api::style::{self, Placed};
use primitive::editor_api::{Language, Layout, Rect};

use crate::draw::{Frame, PxRect};
use crate::sheet::{tidy, Sheet};

/// The window shapes the owner plays on, and one he can set.
pub const PRESETS: &[(&str, u32, u32, bool)] = &[
    ("1920x1080", 1920, 1080, false),
    ("1280x720", 1280, 720, true),
    ("2400x1080", 2400, 1080, true),
];

pub const LANGUAGES: &[(&str, Language)] = &[
    ("en", Language::English),
    ("simple", Language::SimpleEnglish),
    ("ru", Language::Russian),
    ("pl", Language::Polish),
];

pub const PANEL_WIDTH: f32 = 420.0;

/// A number the panel can show and change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Field {
    OffsetX,
    OffsetY,
    SizeW,
    SizeH,
    Scale,
    /// `[table] key`, a plain number in the sheet.
    Number(&'static str, &'static str),
    /// One channel (0..255) of the colour being edited.
    Channel(usize),
    InterfaceSize,
}

/// Whose colour the three channel sliders are editing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColourTarget {
    /// The selected element's own colour.
    Element,
    /// A colour by meaning: `[colour] key`, or `[colour.on_light] key`.
    Role { light: bool, key: &'static str },
}

pub const ROLES: &[&str] = &["text", "faded", "accent", "danger", "good", "gold", "system"];
pub const LIGHT_ROLES: &[&str] = &["text", "faded", "accent", "danger", "good"];
pub const TYPE_ROLES: &[&str] = &["display", "title", "heading", "body", "caption", "note", "count", "overlay"];
pub const SURFACES: &[&str] = &["menu", "world", "reading", "bag", "system"];
pub const MATERIALS: &[&str] = &["stone", "dark", "paper", "leather", "metal"];

/// What a click on the panel does.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Undo,
    Redo,
    Save,
    Revert,
    Shot(i32),
    Preset(usize),
    Custom(i32, i32),
    Touch(bool),
    Language(usize),
    Select(String),
    Step(Field, f64),
    Slider { field: Field, min: f64, max: f64 },
    Hidden,
    ResetElement,
    ElementColour(Option<&'static str>),
    Target(ColourTarget),
    Material(&'static str, &'static str),
}

#[derive(Debug, Clone)]
pub enum Drag {
    None,
    Move { id: String, start: (f32, f32), from: [f64; 2] },
    Resize { id: String, corner: (f32, f32), start: (f32, f32), from: [f64; 2], base: Rect },
    Slider { field: Field, bar: PxRect, min: f64, max: f64 },
}

pub struct App {
    pub sheet: Sheet,
    pub shot: usize,
    pub size: (u32, u32),
    pub preset: Option<usize>,
    pub touch: bool,
    pub language: usize,
    pub interface_size: f32,
    pub built: Built,
    /// The screen's pixels, sRGB bytes, `size` big.
    pub picture: Vec<u8>,
    pub selected: Option<String>,
    pub hovered: Option<String>,
    pub drag: Drag,
    pub target: ColourTarget,
    pub status: String,
    pub scroll: f32,
    /// The panel's controls as last drawn: what a click lands on.
    pub hot: Vec<(PxRect, Act)>,
    /// Where the screen is drawn in the window, and at what scale.
    pub view: (f32, f32, f32),
    pub stale: bool,
}

impl App {
    pub fn new(sheet: Sheet) -> Self {
        preview::wear_the_skin();
        let mut app = Self {
            sheet,
            shot: 0,
            size: (1920, 1080),
            preset: Some(0),
            touch: false,
            language: 2,
            interface_size: 1.0,
            built: Built { vertices: Vec::new(), places: Vec::new(), grow: 1.0 },
            picture: Vec::new(),
            selected: None,
            hovered: None,
            drag: Drag::None,
            target: ColourTarget::Role { light: false, key: "accent" },
            status: String::new(),
            scroll: 0.0,
            hot: Vec::new(),
            view: (0.0, 0.0, 1.0),
            stale: true,
        };
        app.refresh();
        app
    }

    pub fn shot(&self) -> Shot {
        Shot::ALL[self.shot]
    }

    pub fn layout(&self) -> Layout {
        Layout::for_screen(self.size.0 as f32 / self.size.1 as f32, self.interface_size).with_touch(self.touch)
    }

    /// Puts the sheet in force and builds the screen again. Cheap enough
    /// to do on every movement of a drag.
    pub fn refresh(&mut self) {
        match self.sheet.style() {
            Ok(sheet) => style::publish(sheet),
            Err(e) => self.status = format!("ошибка в листе: {e}"),
        }
        let (w, h) = self.size;
        self.built = preview::build(self.shot(), LANGUAGES[self.language].1, w, h, self.interface_size, self.touch);
        self.picture = preview::paint(&self.built, w, h).to_rgba8();
        self.stale = false;
    }

    /// One interface pixel of the screen being edited, in the sheet's units
    /// -- what an arrow key moves by.
    pub fn pixel(&self) -> f64 {
        2.0 / self.size.1 as f64 / self.built.grow as f64
    }

    pub fn placed(&self, id: &str) -> Option<&Placed> {
        self.built.places.iter().find(|p| p.id == id)
    }

    // ---- the screen ----

    /// Window pixels to the screen's own pixels.
    pub fn to_canvas(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (vx, vy, s) = self.view;
        ((x - vx) / s, (y - vy) / s)
    }

    /// The screen's pixels to interface units: x in [-aspect, aspect], y up.
    pub fn to_interface(&self, (px, py): (f32, f32)) -> (f32, f32) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        ((px / w * 2.0 - 1.0) * (w / h), 1.0 - py / h * 2.0)
    }

    pub fn to_canvas_px(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        ((x / (w / h) + 1.0) * 0.5 * w, (1.0 - y) * 0.5 * h)
    }

    /// The element under a point of the screen: the smallest one there,
    /// so a title inside a panel is picked rather than the panel.
    pub fn pick(&self, canvas: (f32, f32)) -> Option<String> {
        let (x, y) = self.to_interface(canvas);
        self.built
            .places
            .iter()
            .filter_map(|p| p.at.map(|r| (p, r)))
            .filter(|(_, r)| r.contains(x, y))
            .min_by(|a, b| (a.1.width() * a.1.height()).total_cmp(&(b.1.width() * b.1.height())))
            .map(|(p, _)| p.id.clone())
    }

    /// The four corners of the selected element, as handles in window pixels.
    pub fn handles(&self) -> Vec<((f32, f32), PxRect)> {
        let Some(at) = self.selected.as_deref().and_then(|id| self.placed(id)).and_then(|p| p.at) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let corner = (if sx < 0.0 { at.x0 } else { at.x1 }, if sy < 0.0 { at.y0 } else { at.y1 });
            let (cx, cy) = self.canvas_to_window(self.to_canvas_px(corner));
            out.push(((sx, sy), PxRect::new(cx - 6.0, cy - 6.0, 12.0, 12.0)));
        }
        out
    }

    pub fn canvas_to_window(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (vx, vy, s) = self.view;
        (vx + x * s, vy + y * s)
    }

    pub fn press_on_screen(&mut self, window: (f32, f32)) {
        let canvas = self.to_canvas(window);
        for (corner, handle) in self.handles() {
            if handle.contains(window) {
                let id = self.selected.clone().unwrap_or_default();
                let base = self.placed(&id).map(|p| p.base).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
                let from = self.sheet.element(&id).size.map_or([0.0, 0.0], |s| [s[0] as f64, s[1] as f64]);
                self.sheet.begin();
                self.drag = Drag::Resize { id, corner, start: canvas, from, base };
                return;
            }
        }
        match self.pick(canvas) {
            Some(id) => {
                let from = self.sheet.element(&id).offset.map_or([0.0, 0.0], |o| [o[0] as f64, o[1] as f64]);
                self.sheet.begin();
                self.selected = Some(id.clone());
                self.drag = Drag::Move { id, start: canvas, from };
            }
            None => self.selected = None,
        }
    }

    /// The mouse moved to `window` with a button held.
    pub fn drag_to(&mut self, window: (f32, f32)) {
        let canvas = self.to_canvas(window);
        let h = self.size.1 as f64;
        let grow = self.built.grow as f64;
        match self.drag.clone() {
            Drag::Move { id, start, from } => {
                // Screen pixels to interface units: the window is 2.0 tall,
                // y up -- and a grown screen moves `grow` times what the
                // sheet says, so the sheet is told `1 / grow` of the drag.
                let dx = (canvas.0 - start.0) as f64 * 2.0 / h / grow;
                let dy = -(canvas.1 - start.1) as f64 * 2.0 / h / grow;
                self.sheet.set_pair(&id, "offset", Some([from[0] + dx, from[1] + dy]));
                self.stale = true;
            }
            Drag::Resize { id, corner, start, from, base } => {
                // The size grows about the centre, so the corner under the
                // hand moves half of it: twice the drag keeps it there.
                let dx = (canvas.0 - start.0) as f64 * 2.0 / h / grow * corner.0 as f64 * 2.0;
                let dy = -(canvas.1 - start.1) as f64 * 2.0 / h / grow * corner.1 as f64 * 2.0;
                let floor_w = -(base.width() as f64 / grow) + 0.01;
                let floor_h = -(base.height() as f64 / grow) + 0.01;
                self.sheet.set_pair(&id, "size", Some([(from[0] + dx).max(floor_w), (from[1] + dy).max(floor_h)]));
                self.stale = true;
            }
            Drag::Slider { field, bar, min, max } => {
                let share = ((window.0 - bar.x) / bar.w).clamp(0.0, 1.0) as f64;
                self.set(field, min + (max - min) * share);
            }
            Drag::None => {}
        }
    }

    pub fn release(&mut self) {
        self.drag = Drag::None;
        self.sheet.commit();
    }

    pub fn nudge(&mut self, dx: f64, dy: f64) {
        let Some(id) = self.selected.clone() else { return };
        let o = self.sheet.element(&id).offset.map_or([0.0, 0.0], |o| [o[0] as f64, o[1] as f64]);
        let p = self.pixel();
        self.sheet.edit(|s| s.set_pair(&id, "offset", Some([o[0] + dx * p, o[1] + dy * p])));
        self.stale = true;
    }

    // ---- fields ----

    pub fn colour_hex(&self, target: ColourTarget) -> Option<String> {
        match target {
            ColourTarget::Element => {
                let id = self.selected.as_deref()?;
                self.sheet.string(&["element", id], "colour")
            }
            ColourTarget::Role { light: false, key } => self.sheet.string(&["colour"], key),
            ColourTarget::Role { light: true, key } => self.sheet.string(&["colour", "on_light"], key),
        }
    }

    fn set_colour_hex(&mut self, target: ColourTarget, hex: &str) {
        match target {
            ColourTarget::Element => {
                if let Some(id) = self.selected.clone() {
                    self.sheet.set_colour(&id, Some(hex));
                }
            }
            ColourTarget::Role { light: false, key } => self.sheet.set_string(&["colour"], key, hex),
            ColourTarget::Role { light: true, key } => self.sheet.set_string(&["colour", "on_light"], key, hex),
        }
        self.stale = true;
    }

    pub fn get(&self, field: Field) -> f64 {
        let o = self.selected.as_deref().map(|id| self.sheet.element(id)).unwrap_or_default();
        match field {
            Field::OffsetX => o.offset.map_or(0.0, |v| v[0] as f64),
            Field::OffsetY => o.offset.map_or(0.0, |v| v[1] as f64),
            Field::SizeW => o.size.map_or(0.0, |v| v[0] as f64),
            Field::SizeH => o.size.map_or(0.0, |v| v[1] as f64),
            Field::Scale => o.scale.map_or(1.0, |v| v as f64),
            Field::Number(table, key) => self.sheet.number(table, key).unwrap_or(0.0),
            Field::Channel(c) => {
                self.colour_hex(self.target).and_then(|h| bytes(&h)).map_or(0.0, |b| b[c] as f64)
            }
            Field::InterfaceSize => self.interface_size as f64,
        }
    }

    pub fn set(&mut self, field: Field, value: f64) {
        let id = self.selected.clone();
        let o = id.as_deref().map(|id| self.sheet.element(id)).unwrap_or_default();
        let pair = |v: Option<[f32; 2]>| v.map_or([0.0, 0.0], |v| [v[0] as f64, v[1] as f64]);
        match (field, id) {
            (Field::OffsetX, Some(id)) => self.sheet.set_pair(&id, "offset", Some([value, pair(o.offset)[1]])),
            (Field::OffsetY, Some(id)) => self.sheet.set_pair(&id, "offset", Some([pair(o.offset)[0], value])),
            (Field::SizeW, Some(id)) => self.sheet.set_pair(&id, "size", Some([value, pair(o.size)[1]])),
            (Field::SizeH, Some(id)) => self.sheet.set_pair(&id, "size", Some([pair(o.size)[0], value])),
            (Field::Scale, Some(id)) => self.sheet.set_scale(&id, Some(value.clamp(0.3, 4.0))),
            (Field::Number(table, key), _) => {
                let value = if table == "type" { value.clamp(0.3, 6.0) } else { value.max(0.0) };
                self.sheet.set_number(table, key, value)
            }
            (Field::Channel(c), _) => {
                let mut b = self.colour_hex(self.target).and_then(|h| bytes(&h)).unwrap_or([255, 255, 255, 255]);
                b[c] = value.round().clamp(0.0, 255.0) as u8;
                let hex = if b[3] == 255 {
                    format!("#{:02x}{:02x}{:02x}", b[0], b[1], b[2])
                } else {
                    format!("#{:02x}{:02x}{:02x}{:02x}", b[0], b[1], b[2], b[3])
                };
                self.set_colour_hex(self.target, &hex);
            }
            (Field::InterfaceSize, _) => self.interface_size = tidy(value.clamp(0.5, 4.0)) as f32,
            _ => return,
        }
        self.stale = true;
    }

    // ---- the panel ----

    pub fn act(&mut self, act: Act, at: (f32, f32)) {
        match act {
            Act::Undo => {
                if self.sheet.undo() {
                    self.status = "отменено".into();
                }
            }
            Act::Redo => {
                if self.sheet.redo() {
                    self.status = "возвращено".into();
                }
            }
            Act::Save => self.save(),
            Act::Revert => {
                self.status = match self.sheet.revert() {
                    Ok(()) => "перечитано с диска".into(),
                    Err(e) => e,
                }
            }
            Act::Shot(by) => {
                let n = Shot::ALL.len() as i32;
                self.shot = (self.shot as i32 + by).rem_euclid(n) as usize;
                self.selected = None;
                self.scroll = 0.0;
            }
            Act::Preset(i) => {
                let (_, w, h, touch) = PRESETS[i];
                self.size = (w, h);
                self.touch = touch;
                self.preset = Some(i);
            }
            Act::Custom(dw, dh) => {
                self.preset = None;
                self.size = ((self.size.0 as i32 + dw).clamp(320, 4096) as u32, (self.size.1 as i32 + dh).clamp(240, 4096) as u32);
            }
            Act::Touch(on) => self.touch = on,
            Act::Language(i) => self.language = i,
            Act::Select(id) => self.selected = Some(id),
            Act::Step(field, by) => {
                let v = self.get(field) + by;
                self.sheet.begin();
                self.set(field, v);
                self.sheet.commit();
            }
            Act::Slider { field, min, max } => {
                let bar = self.hot.iter().find(|(_, a)| matches!(a, Act::Slider { field: f, .. } if *f == field)).map(|(r, _)| *r);
                if let Some(bar) = bar {
                    self.sheet.begin();
                    self.drag = Drag::Slider { field, bar, min, max };
                    self.drag_to(at);
                }
            }
            Act::Hidden => {
                if let Some(id) = self.selected.clone() {
                    let hidden = self.sheet.element(&id).hidden;
                    self.sheet.edit(|s| s.set_hidden(&id, !hidden));
                }
            }
            Act::ResetElement => {
                if let Some(id) = self.selected.clone() {
                    self.sheet.edit(|s| s.reset(&id));
                    self.status = format!("{id}: как было");
                }
            }
            Act::ElementColour(role) => {
                if let Some(id) = self.selected.clone() {
                    let hex = role.and_then(|key| self.sheet.string(&["colour"], key));
                    self.sheet.edit(|s| s.set_colour(&id, hex.as_deref()));
                    if hex.is_some() {
                        self.target = ColourTarget::Element;
                    }
                }
            }
            Act::Target(t) => self.target = t,
            Act::Material(surface, material) => {
                self.sheet.edit(|s| s.set_string(&["material"], surface, material));
            }
        }
        self.stale = true;
    }

    pub fn save(&mut self) {
        self.status = match self.sheet.save() {
            Ok(()) => format!("сохранено: {}", self.sheet.path.display()),
            Err(e) => e,
        };
    }

    /// Draws the whole window: the screen, the marks over it, the panel.
    pub fn draw(&mut self, frame: &mut Frame) {
        if self.stale {
            self.refresh();
        }
        let (fw, fh) = (frame.w as f32, frame.h as f32);
        frame.clear([38, 40, 46, 255]);
        // The screen, fitted into what the panel leaves.
        let room_w = (fw - PANEL_WIDTH - 24.0).max(64.0);
        let room_h = (fh - 48.0).max(64.0);
        let s = (room_w / self.size.0 as f32).min(room_h / self.size.1 as f32);
        let (vw, vh) = (self.size.0 as f32 * s, self.size.1 as f32 * s);
        let vx = 12.0 + (room_w - vw) / 2.0;
        let vy = 36.0 + (room_h - vh) / 2.0;
        self.view = (vx.floor(), vy.floor(), s);
        frame.blit_scaled(&self.picture, self.size.0, self.size.1, self.view);
        frame.outline(PxRect::new(self.view.0 - 1.0, self.view.1 - 1.0, vw + 2.0, vh + 2.0), [90, 94, 104, 255], 1.0);
        let title = format!(
            "{}  {}x{}  {}  {}{}",
            self.shot().name(),
            self.size.0,
            self.size.1,
            if self.touch { "палец" } else { "мышь" },
            LANGUAGES[self.language].0,
            if self.sheet.dirty() { "   * не сохранено" } else { "" }
        );
        frame.text(12.0, 10.0, &title, [230, 230, 230, 255], 2.0);

        // The finger floor: anything pressable smaller than the game's
        // own `Layout::finger` on a phone is outlined in red.
        let finger = self.layout().finger();
        if finger > 0.0 {
            for p in &self.built.places {
                let Some(r) = p.at else { continue };
                if p.id.ends_with(".title") {
                    continue;
                }
                if r.width().min(r.height()) < finger - 1e-4 {
                    frame.outline(self.window_rect(r), [235, 50, 40, 255], 2.0);
                }
            }
        }
        if let Some(r) = self.hovered.as_deref().and_then(|id| self.placed(id)).and_then(|p| p.at) {
            frame.outline(self.window_rect(r), [120, 200, 255, 160], 1.0);
        }
        if let Some(id) = self.selected.clone() {
            if let Some(r) = self.placed(&id).and_then(|p| p.at) {
                let wr = self.window_rect(r);
                frame.outline(wr, [255, 210, 60, 255], 2.0);
                for (_, h) in self.handles() {
                    frame.fill(h, [255, 210, 60, 255]);
                }
                frame.text(wr.x, (wr.y - 20.0).max(36.0), &id, [255, 220, 90, 255], 2.0);
            }
        }
        self.draw_panel(frame);
    }

    fn window_rect(&self, r: Rect) -> PxRect {
        let (x0, y0) = self.canvas_to_window(self.to_canvas_px((r.x0, r.y1)));
        let (x1, y1) = self.canvas_to_window(self.to_canvas_px((r.x1, r.y0)));
        PxRect::new(x0, y0, x1 - x0, y1 - y0)
    }

    fn draw_panel(&mut self, frame: &mut Frame) {
        let x0 = frame.w as f32 - PANEL_WIDTH;
        frame.fill(PxRect::new(x0, 0.0, PANEL_WIDTH, frame.h as f32), [26, 27, 31, 255]);
        let mut p = Panel { frame, x: x0 + 12.0, w: PANEL_WIDTH - 24.0, y: 10.0 - self.scroll, hot: Vec::new() };

        p.heading("РЕДАКТОР ИНТЕРФЕЙСА");
        p.buttons(&[
            ("Назад", Act::Undo, false),
            ("Вперёд", Act::Redo, false),
            ("Сохранить", Act::Save, self.sheet.dirty()),
            ("С диска", Act::Revert, false),
        ]);
        if !self.status.is_empty() {
            p.note(&self.status.clone());
        }

        p.heading("Экран");
        p.buttons(&[("<", Act::Shot(-1), false), (self.shot().name(), Act::Shot(0), true), (">", Act::Shot(1), false)]);
        let presets: Vec<(&str, Act, bool)> =
            PRESETS.iter().enumerate().map(|(i, (name, ..))| (*name, Act::Preset(i), self.preset == Some(i))).collect();
        p.buttons(&presets);
        let custom = format!("{}x{}", self.size.0, self.size.1);
        p.buttons(&[
            ("Ш-", Act::Custom(-80, 0), false),
            ("Ш+", Act::Custom(80, 0), false),
            (&custom, Act::Custom(0, 0), self.preset.is_none()),
            ("В-", Act::Custom(0, -40), false),
            ("В+", Act::Custom(0, 40), false),
        ]);
        p.buttons(&[("мышь", Act::Touch(false), !self.touch), ("палец", Act::Touch(true), self.touch)]);
        let langs: Vec<(&str, Act, bool)> =
            LANGUAGES.iter().enumerate().map(|(i, (n, _))| (*n, Act::Language(i), self.language == i)).collect();
        p.buttons(&langs);
        p.slider("размер UI", Field::InterfaceSize, self.get(Field::InterfaceSize), 0.5, 2.5, 0.05);

        p.heading("Выбранный элемент");
        match self.selected.clone() {
            None => p.note("щёлкните элемент на экране"),
            Some(id) => {
                p.line(&id, [255, 220, 90, 255]);
                let px = self.pixel();
                p.slider("сдвиг x", Field::OffsetX, self.get(Field::OffsetX), -1.0, 1.0, px);
                p.slider("сдвиг y", Field::OffsetY, self.get(Field::OffsetY), -1.0, 1.0, px);
                p.slider("ширина +", Field::SizeW, self.get(Field::SizeW), -0.5, 0.5, px);
                p.slider("высота +", Field::SizeH, self.get(Field::SizeH), -0.5, 0.5, px);
                p.slider("текст x", Field::Scale, self.get(Field::Scale), 0.3, 3.0, 0.05);
                let o = self.sheet.element(&id);
                let mut swatches: Vec<(Option<[u8; 4]>, Act)> = vec![(None, Act::ElementColour(None))];
                for key in ROLES {
                    swatches.push((self.sheet.string(&["colour"], key).and_then(|h| bytes(&h)), Act::ElementColour(Some(key))));
                }
                p.swatches("цвет", &swatches, o.colour.is_some());
                if o.colour.is_some() {
                    p.buttons(&[("править его цвет", Act::Target(ColourTarget::Element), self.target == ColourTarget::Element)]);
                }
                p.buttons(&[
                    (if o.hidden { "показать" } else { "скрыть" }, Act::Hidden, o.hidden),
                    ("сбросить элемент", Act::ResetElement, false),
                ]);
                let finger = self.layout().finger();
                if let Some(r) = self.placed(&id).and_then(|p| p.at) {
                    if finger > 0.0 && r.width().min(r.height()) < finger - 1e-4 && !id.ends_with(".title") {
                        p.line("меньше пальца на телефоне!", [255, 90, 70, 255]);
                    }
                }
            }
        }

        p.heading("Элементы этого экрана");
        let ids: Vec<(String, bool)> = self.built.places.iter().map(|pl| (pl.id.clone(), pl.at.is_none())).collect();
        for (id, hidden) in ids {
            let label = if hidden { format!("{id}  (скрыт)") } else { id.clone() };
            let on = self.selected.as_deref() == Some(id.as_str());
            p.row(&label, Act::Select(id), on);
        }

        p.heading("Размеры текста");
        for key in TYPE_ROLES {
            p.slider(key, Field::Number("type", key), self.get(Field::Number("type", key)), 0.3, 6.0, 0.05);
        }
        p.heading("Ритм и отступы");
        for key in ["leading", "title_air", "title_to_body"] {
            p.slider(key, Field::Number("rhythm", key), self.get(Field::Number("rhythm", key)), 0.0, 32.0, 0.5);
        }
        for key in ["pad", "gap", "button_text"] {
            p.slider(key, Field::Number("space", key), self.get(Field::Number("space", key)), 0.0, 0.15, 0.001);
        }

        p.heading("Цвета по смыслу");
        for (light, keys) in [(false, ROLES), (true, LIGHT_ROLES)] {
            let swatches: Vec<(Option<[u8; 4]>, Act)> = keys
                .iter()
                .map(|key| {
                    let t = ColourTarget::Role { light, key };
                    (self.colour_hex(t).and_then(|h| bytes(&h)), Act::Target(t))
                })
                .collect();
            p.swatches(if light { "на бумаге" } else { "на тёмном" }, &swatches, false);
        }
        let name = match self.target {
            ColourTarget::Element => "цвет элемента".to_string(),
            ColourTarget::Role { light, key } => format!("{key}{}", if light { " (бумага)" } else { "" }),
        };
        let hex = self.colour_hex(self.target).unwrap_or_else(|| "-".into());
        p.line(&format!("правится: {name}  {hex}"), [200, 200, 200, 255]);
        for (c, label) in ["R", "G", "B"].iter().enumerate() {
            p.slider(label, Field::Channel(c), self.get(Field::Channel(c)), 0.0, 255.0, 1.0);
        }

        p.heading("Материалы");
        for surface in SURFACES {
            let current = self.sheet.string(&["material"], surface);
            p.line(surface, [200, 200, 200, 255]);
            let row: Vec<(&str, Act, bool)> = MATERIALS
                .iter()
                .map(|m| (*m, Act::Material(surface, m), current.as_deref() == Some(*m)))
                .collect();
            p.buttons(&row);
        }
        p.note("стрелки: сдвиг на пиксель (Shift x10)");
        p.note("Ctrl+Z / Ctrl+Y / Ctrl+S, Del: сбросить");
        p.note("PgUp/PgDn: экран, H: скрыть, Esc: снять");
        let bottom = p.y + self.scroll;
        self.hot = p.hot;
        let max_scroll = (bottom - frame.h as f32 + 20.0).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max_scroll);
    }
}

/// `"#rrggbb"` / `"#rrggbbaa"` to bytes.
pub fn bytes(hex: &str) -> Option<[u8; 4]> {
    let h = hex.trim().strip_prefix('#')?;
    if !(h.len() == 6 || h.len() == 8) || !h.is_ascii() {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?, if h.len() == 8 { b(6)? } else { 255 }])
}

/// The panel being laid out top to bottom, one row at a time.
struct Panel<'a> {
    frame: &'a mut Frame,
    x: f32,
    w: f32,
    y: f32,
    hot: Vec<(PxRect, Act)>,
}

const ROW: f32 = 26.0;

impl Panel<'_> {
    fn heading(&mut self, text: &str) {
        self.y += 8.0;
        self.frame.text(self.x, self.y + 4.0, text, [255, 205, 110, 255], 2.0);
        self.y += ROW;
    }

    fn line(&mut self, text: &str, colour: [u8; 4]) {
        self.frame.text(self.x, self.y + 4.0, text, colour, 2.0);
        self.y += ROW - 4.0;
    }

    fn note(&mut self, text: &str) {
        self.line(text, [170, 170, 175, 255]);
    }

    fn row(&mut self, text: &str, act: Act, on: bool) {
        let r = PxRect::new(self.x, self.y, self.w, ROW - 4.0);
        if on {
            self.frame.fill(r, [70, 64, 40, 255]);
        }
        self.frame.text(self.x + 4.0, self.y + 2.0, text, if on { [255, 220, 90, 255] } else { [210, 210, 215, 255] }, 2.0);
        self.hot.push((r, act));
        self.y += ROW - 4.0;
    }

    fn buttons(&mut self, items: &[(&str, Act, bool)]) {
        let gap = 4.0;
        let total: f32 = items.iter().map(|(t, ..)| t.chars().count() as f32 * 12.0 + 14.0).sum::<f32>()
            + gap * (items.len() as f32 - 1.0);
        let stretch = (self.w / total).max(0.2);
        let mut x = self.x;
        for (text, act, on) in items {
            let w = (text.chars().count() as f32 * 12.0 + 14.0) * stretch;
            let r = PxRect::new(x, self.y, w, ROW - 2.0);
            self.frame.fill(r, if *on { [96, 84, 46, 255] } else { [52, 54, 62, 255] });
            self.frame.outline(r, [82, 86, 98, 255], 1.0);
            let tw = text.chars().count() as f32 * 12.0;
            let scale = if tw > w - 6.0 { 1.0 } else { 2.0 };
            let tw = text.chars().count() as f32 * 6.0 * scale;
            self.frame.text(x + (w - tw) / 2.0, self.y + (ROW - 2.0 - 9.0 * scale) / 2.0, text, [235, 235, 235, 255], scale);
            self.hot.push((r, act.clone()));
            x += w + gap;
        }
        self.y += ROW + 2.0;
    }

    fn slider(&mut self, label: &str, field: Field, value: f64, min: f64, max: f64, step: f64) {
        self.frame.text(self.x, self.y + 4.0, label, [200, 200, 205, 255], 2.0);
        let shown = if step >= 1.0 { format!("{value:.0}") } else if step >= 0.05 { format!("{value:.2}") } else { format!("{value:.4}") };
        let bx = self.x + 160.0;
        let bw = self.w - 160.0 - 2.0 * 30.0 - 8.0;
        let bar = PxRect::new(bx, self.y + 3.0, bw, ROW - 8.0);
        self.frame.fill(bar, [44, 46, 54, 255]);
        let share = ((value - min) / (max - min)).clamp(0.0, 1.0) as f32;
        self.frame.fill(PxRect::new(bx, self.y + 3.0, bw * share, ROW - 8.0), [92, 110, 140, 255]);
        self.frame.text(bx + 6.0, self.y + 4.0, &shown, [240, 240, 240, 255], 2.0);
        self.hot.push((bar, Act::Slider { field, min, max }));
        let minus = PxRect::new(bx + bw + 4.0, self.y + 1.0, 28.0, ROW - 4.0);
        let plus = PxRect::new(bx + bw + 36.0, self.y + 1.0, 28.0, ROW - 4.0);
        for (r, t, by) in [(minus, "-", -step), (plus, "+", step)] {
            self.frame.fill(r, [52, 54, 62, 255]);
            self.frame.text(r.x + 8.0, r.y + 2.0, t, [235, 235, 235, 255], 2.0);
            self.hot.push((r, Act::Step(field, by)));
        }
        self.y += ROW;
    }

    fn swatches(&mut self, label: &str, items: &[(Option<[u8; 4]>, Act)], _on: bool) {
        self.frame.text(self.x, self.y + 4.0, label, [200, 200, 205, 255], 2.0);
        let mut x = self.x + 130.0;
        for (colour, act) in items {
            let r = PxRect::new(x, self.y + 1.0, 28.0, ROW - 4.0);
            match colour {
                Some(c) => self.frame.fill(r, *c),
                None => {
                    self.frame.fill(r, [52, 54, 62, 255]);
                    self.frame.text(r.x + 8.0, r.y + 2.0, "x", [235, 235, 235, 255], 2.0);
                }
            }
            self.frame.outline(r, [120, 124, 136, 255], 1.0);
            self.hot.push((r, act.clone()));
            x += 32.0;
        }
        self.y += ROW;
    }
}
