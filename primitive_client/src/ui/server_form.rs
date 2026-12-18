//! A window the server opened: laid out here, drawn in the game's own
//! skin, answered by mouse, keyboard or finger.
//!
//! ## The layout is the client's
//!
//! What the server sends is a column -- text, boxes, buttons, ticks,
//! sliders, choices -- and nothing about where they go (`primitive_shared::form`
//! says why). This file turns the column into rectangles: one row per
//! thing, the full width of the panel, a finger tall on a phone, stacked
//! top to bottom and scrolled when there is more than the glass holds. On
//! a phone with a box focused, the keyboard covers the bottom of the
//! glass, so the panel is packed above it and the focused box is scrolled
//! into what is left -- the way every other form in the game behaves.
//!
//! **[`ServerForm::plan`] is the only place a rectangle is decided.** The
//! menu draws from it and hit-tests from it in the same pass
//! (`Menu::build_server_form`), which is the rule this interface is held
//! to: anything that hit-tests must be the exact inverse of what draws it.
//!
//! ## It must look like the server's, not the game's
//!
//! A server can write anything in a window, including "enter your account
//! password" over a panel that looks exactly like the game's own settings.
//! So every server window wears a frame no game screen has -- a blue rim,
//! the colour of nothing else in the interface -- and a band under its
//! title that says, in the player's language, that this window comes from
//! the server and which server: the name *the player* gave the entry, or
//! its address, never the name the server gives itself. A server cannot
//! draw outside its rows, so it cannot cover the band or paint the frame
//! another colour.

use primitive_shared::form::{self, FormElement, FormId, FormValue, InputKind};
use primitive_shared::protocol::ClientMessage;

use crate::ui::field::TextField;
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter, Rect};

/// The server's colour: the rim round its windows and the band that names
/// it. A clear blue, because nothing else in the interface is blue -- the
/// game's own screens are stone and amber.
pub const SERVER_EDGE: [f32; 4] = [0.36, 0.66, 0.98, 1.0];
/// The band's floor, dark enough under white writing.
const SERVER_BAND: [f32; 4] = [0.06, 0.16, 0.30, 1.0];

/// One thing on a server's window that can be pressed or typed into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Field(usize),
    Button(usize),
    Tick(usize),
    Slider(usize),
    /// A choice's box: opens or closes its list.
    Choice(usize),
    /// One of a choice's options, while its list is open.
    Pick(usize, u16),
    /// The cross in the corner.
    Close,
}

/// What the player has done to one element so far.
#[derive(Debug, Clone)]
enum Slot {
    Nothing,
    Text(TextField),
    Tick(bool),
    Value(f32),
    Choice(u16),
}

/// The open window.
#[derive(Debug, Clone)]
pub struct ServerForm {
    /// Who it is from, as the player knows the server.
    from: String,
    id: FormId,
    title: String,
    elements: Vec<FormElement>,
    slots: Vec<Slot>,
    /// The box being typed into.
    pub focus: Option<usize>,
    /// The choice whose list is open.
    open_choice: Option<usize>,
    /// How far down the column has been scrolled, in interface units.
    scroll: f32,
    /// Bring the focused box onto the glass at the next layout.
    ///
    /// **Once, when the focus moves, and not on every frame.** Kept on
    /// every frame, a player with the keyboard up who scrolls down to reach
    /// the button under the box is scrolled straight back up to the box --
    /// and on a phone that is the button they cannot press.
    reveal: bool,
}

/// What one row of the column is.
#[derive(Debug, Clone, PartialEq)]
pub enum RowKind {
    Paragraph(Vec<String>),
    Label(String),
    Field,
    Button,
    Tick,
    Slider,
    Choice,
    Pick(u16),
}

#[derive(Debug, Clone)]
pub struct Row {
    pub element: usize,
    pub kind: RowKind,
    pub rect: Rect,
    pub part: Option<Part>,
}

/// Where everything goes, this frame, on this screen.
#[derive(Debug, Clone)]
pub struct Plan {
    pub panel: Rect,
    pub close: Rect,
    /// The band under the title that names the server.
    pub band: Rect,
    /// The part of the panel the rows scroll in.
    pub body: Rect,
    /// The rows that are on the glass, in the order they are drawn.
    pub rows: Vec<Row>,
    pub title_top: f32,
    pub text_scale: f32,
    pub label_scale: f32,
    /// How much further the column could scroll.
    pub max_scroll: f32,
    /// The whole column's height, on the glass or not.
    pub column: f32,
    /// How far down it is scrolled, as this layout settled it.
    pub scroll: f32,
}

/// The track of a slider in its row: the row less the room its reading
/// takes on the right. One function for the drawing and for the finger
/// that lands on it, which have to agree to the hundredth.
pub fn slider_track(row: Rect, content: f32) -> Rect {
    Rect::new(
        row.x0,
        row.centre_y() - 0.012 * content,
        row.x1 - 0.16 * content,
        row.centre_y() + 0.012 * content,
    )
}

/// Words broken to fit `width` at `scale`, measured rather than counted:
/// the font is not monospaced, and a count of characters is a line that
/// runs past the panel's edge in Cyrillic and stops short in Latin.
fn wrap_to(text: &str, width: f32, scale: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if current.is_empty() { word.to_string() } else { format!("{current} {word}") };
            if !current.is_empty() && widgets::measure(&candidate, scale) > width {
                lines.push(std::mem::take(&mut current));
                current = word.to_string();
            } else {
                current = candidate;
            }
            // A single word wider than the line is cut rather than left
            // to run out of the panel.
            while widgets::measure(&current, scale) > width && current.chars().count() > 1 {
                let fit = widgets::fit(&current, scale, width);
                let taken = fit.trim_end_matches("...").chars().count().max(1);
                let head: String = current.chars().take(taken).collect();
                let tail: String = current.chars().skip(taken).collect();
                lines.push(head);
                current = tail;
            }
        }
        lines.push(current);
    }
    lines
}

impl ServerForm {
    /// A window as it arrived, or why it will not be drawn.
    ///
    /// Checked against the same limits the server checks before sending
    /// (`form::check`), because the server is not necessarily one that
    /// ran that code -- and a window past them is refused whole rather
    /// than drawn cut short.
    pub fn new(from: &str, id: FormId, title: String, elements: Vec<FormElement>) -> Result<Self, form::FormProblem> {
        form::check(&id, &title, &elements)?;
        let slots = elements.iter().map(Self::fresh_slot).collect();
        let focus = elements
            .iter()
            .position(|e| matches!(e, FormElement::Input { .. }));
        Ok(Self {
            from: from.to_string(),
            id,
            title,
            elements,
            slots,
            focus,
            open_choice: None,
            scroll: 0.0,
            reveal: true,
        })
    }

    /// Moves the keyboard to box `index`, and brings it onto the glass.
    pub fn set_focus(&mut self, index: usize) {
        self.focus = Some(index);
        self.reveal = true;
    }

    /// Keeps the scroll a layout settled on, so the next one starts from it.
    pub fn settle(&mut self, plan: &Plan) {
        self.scroll = plan.scroll;
        self.reveal = false;
    }

    fn fresh_slot(element: &FormElement) -> Slot {
        match element {
            FormElement::Text(_) | FormElement::Button { .. } => Slot::Nothing,
            FormElement::Input { value, .. } => Slot::Text(TextField::with(value.clone())),
            FormElement::Checkbox { checked, .. } => Slot::Tick(*checked),
            FormElement::Slider { value, .. } => Slot::Value(*value),
            FormElement::Dropdown { selected, .. } => Slot::Choice(*selected),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The window changed by the server. What the player typed survives
    /// where the element is the same kind with the same label -- except a
    /// password, which is emptied: the one that was refused is the one
    /// thing nobody should have to delete by hand.
    pub fn update(&mut self, elements: Vec<FormElement>) -> Result<(), form::FormProblem> {
        form::check(&self.id, &self.title, &elements)?;
        let label = |e: &FormElement| -> Option<(std::mem::Discriminant<FormElement>, String)> {
            let text = match e {
                FormElement::Input { label, .. }
                | FormElement::Checkbox { label, .. }
                | FormElement::Slider { label, .. }
                | FormElement::Dropdown { label, .. } => label.clone(),
                _ => return None,
            };
            Some((std::mem::discriminant(e), text))
        };
        // Labels need not be unique. Match occurrences one-to-one so that
        // rebuilding a form cannot copy the first answer over the second.
        let mut used = vec![false; self.elements.len()];
        let mut focus = None;
        let slots = elements
            .iter()
            .enumerate()
            .map(|(new_index, new)| {
                let old_index = self
                    .elements
                    .iter()
                    .enumerate()
                    .find(|(i, old)| !used[*i] && label(old).is_some() && label(old) == label(new)
                        && !matches!((old, new), (FormElement::Input {kind: a, ..}, FormElement::Input {kind: b, ..}) if a != b))
                    .map(|(i, _)| i);
                if let Some(i) = old_index {
                    used[i] = true;
                    if self.focus == Some(i) { focus = Some(new_index); }
                }
                let kept = old_index.map(|at| self.slots[at].clone());
                match (new, kept) {
                    (FormElement::Input { kind: InputKind::Secret, .. }, _) => Slot::Text(TextField::new()),
                    (FormElement::Dropdown { options, selected, .. }, Some(Slot::Choice(c))) => {
                        let chosen = old_index.and_then(|i| match &self.elements[i] {
                            FormElement::Dropdown { options, .. } => options.get(c as usize),
                            _ => None,
                        });
                        Slot::Choice(chosen.and_then(|name| options.iter().position(|o| o == name)).map_or(*selected, |i| i as u16))
                    }
                    (FormElement::Slider { min, max, step, .. }, Some(Slot::Value(v))) => Slot::Value(snap(v, *min, *max, *step)),
                    (FormElement::Input { max_chars, .. }, Some(Slot::Text(text)))
                        if text.chars() <= *max_chars as usize =>
                    {
                        Slot::Text(text)
                    }
                    (FormElement::Checkbox { .. }, Some(Slot::Tick(t))) => Slot::Tick(t),
                    (new, _) => Self::fresh_slot(new),
                }
            })
            .collect();
        self.elements = elements;
        self.slots = slots;
        self.focus = focus;
        if !matches!(self.focus.and_then(|f| self.elements.get(f)), Some(FormElement::Input { .. })) {
            self.focus = self.elements.iter().position(|e| matches!(e, FormElement::Input { .. }));
        }
        // ...and the cursor goes back to the first empty password box, which
        // is where the answer to "wrong password" is typed.
        if let Some(empty_secret) = self.elements.iter().position(|e| {
            matches!(e, FormElement::Input { kind: InputKind::Secret, .. })
        }) {
            self.focus = Some(empty_secret);
        }
        self.open_choice = None;
        self.reveal = true;
        Ok(())
    }

    /// The answer as it stands: every element's value, in order.
    pub fn values(&self) -> Vec<FormValue> {
        self.slots
            .iter()
            .map(|slot| match slot {
                Slot::Nothing => FormValue::None,
                Slot::Text(text) => FormValue::Text(text.text().to_string()),
                Slot::Tick(t) => FormValue::Bool(*t),
                Slot::Value(v) => FormValue::Number(*v),
                Slot::Choice(c) => FormValue::Choice(*c),
            })
            .collect()
    }

    /// The message that sends the window, pressed by `button` (or by the
    /// Enter key, which is the first button).
    pub fn submit(&self, button: Option<usize>) -> ClientMessage {
        let button = button.or_else(|| self.first_button()).map(|b| b as u16);
        ClientMessage::FormSubmit {
            id: self.id.clone(),
            button,
            values: self.values(),
        }
    }

    pub fn close_message(&self) -> ClientMessage {
        ClientMessage::FormClosed { id: self.id.clone() }
    }

    fn first_button(&self) -> Option<usize> {
        self.elements.iter().position(|e| matches!(e, FormElement::Button { .. }))
    }

    /// The text of a box, for typing and for the phone's editor.
    pub fn text(&self, index: usize) -> Option<&TextField> {
        match self.slots.get(index) {
            Some(Slot::Text(text)) => Some(text),
            _ => None,
        }
    }

    pub fn text_mut(&mut self, index: usize) -> Option<&mut TextField> {
        match self.slots.get_mut(index) {
            Some(Slot::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The most a box takes.
    pub fn max_chars(&self, index: usize) -> usize {
        match self.elements.get(index) {
            Some(FormElement::Input { max_chars, .. }) => *max_chars as usize,
            _ => 0,
        }
    }

    pub fn kind(&self, index: usize) -> Option<InputKind> {
        match self.elements.get(index) {
            Some(FormElement::Input { kind, .. }) => Some(*kind),
            _ => None,
        }
    }

    pub fn unfinished_number(&self) -> Option<usize> {
        (0..self.slots.len()).find(|&i| self.kind(i) == Some(InputKind::Number)
            && self.text(i).is_some_and(|field| !field.text().is_empty() && !form::is_number_text(field.text())))
    }

    /// Whether `c` may go into box `index` at all: a number box takes a
    /// number and nothing else. The glyph filter and the length are the
    /// caller's, as they are for every other field.
    pub fn accepts(&self, index: usize, c: char) -> bool {
        match self.kind(index) {
            Some(InputKind::Number) => {
                let Some(text) = self.text(index) else { return false };
                let mut after = text.clone();
                after.insert(c);
                matches!(after.text(), "-" | "." | "-.") || form::is_number_text(after.text())
            }
            Some(_) => !c.is_control(),
            None => false,
        }
    }

    /// The next box after the focused one, round to the first.
    pub fn next_field(&self) -> Option<usize> {
        let boxes: Vec<usize> = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e, FormElement::Input { .. }))
            .map(|(i, _)| i)
            .collect();
        let at = self.focus.and_then(|f| boxes.iter().position(|b| *b == f));
        match at {
            Some(i) => boxes.get((i + 1) % boxes.len()).copied(),
            None => boxes.first().copied(),
        }
    }

    pub fn toggle(&mut self, index: usize) {
        if let Some(Slot::Tick(t)) = self.slots.get_mut(index) {
            *t = !*t;
        }
    }

    /// Opens or closes a choice's list.
    pub fn open_or_close(&mut self, index: usize) {
        self.open_choice = if self.open_choice == Some(index) { None } else { Some(index) };
    }

    pub fn pick(&mut self, index: usize, option: u16) {
        if let (Some(Slot::Choice(c)), Some(FormElement::Dropdown { options, .. })) =
            (self.slots.get_mut(index), self.elements.get(index))
        {
            if (option as usize) < options.len() {
                *c = option;
            }
        }
        self.open_choice = None;
    }

    /// Sets a slider from where along its track it was touched, snapped to
    /// its steps.
    pub fn slide(&mut self, index: usize, track: Rect, x: f32) {
        if let (Some(Slot::Value(v)), Some(FormElement::Slider { min, max, step, .. })) =
            (self.slots.get_mut(index), self.elements.get(index))
        {
            let along = ((x - track.x0) / track.width().max(1e-6)).clamp(0.0, 1.0);
            let raw = min + along * (max - min);
            *v = snap(raw, *min, *max, *step);
        }
    }

    /// Moves the column by `rows` finger-heights.
    pub fn scroll_by(&mut self, amount: f32) {
        self.scroll = (self.scroll + amount).max(0.0);
    }

    /// A fingerprint of everything the picture depends on, for the menu's
    /// redraw key.
    pub fn fingerprint(&self, hasher: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.id.hash(hasher);
        self.title.hash(hasher);
        self.from.hash(hasher);
        self.elements.len().hash(hasher);
        for (element, slot) in self.elements.iter().zip(&self.slots) {
            format!("{element:?}").hash(hasher);
            match slot {
                Slot::Nothing => 0u8.hash(hasher),
                Slot::Text(text) => {
                    text.text().hash(hasher);
                    text.caret().hash(hasher);
                    text.selection().hash(hasher);
                }
                Slot::Tick(t) => t.hash(hasher),
                Slot::Value(v) => v.to_bits().hash(hasher),
                Slot::Choice(c) => c.hash(hasher),
            }
        }
        self.focus.hash(hasher);
        self.open_choice.hash(hasher);
        self.scroll.to_bits().hash(hasher);
    }

    /// Everything's rectangle, on this screen, this frame.
    ///
    /// `typing` is "the phone's keyboard is up": the panel is then packed
    /// against the top of the glass and ends where the keyboard begins.
    pub fn plan(&self, layout: widgets::Layout, typing: bool) -> Plan {
        let finger = layout.finger();
        let half = layout.panel_half_width(0.85);
        let pad = layout.at(0.04);
        let gap = layout.at(0.022);
        let text_scale = layout.content() * 0.85;
        let label_scale = layout.content() * 0.80;
        let box_height = layout.at(0.10).max(finger);
        let close_side = layout.at(0.07).max(finger);
        let header = (layout.at(0.12)).max(close_side + layout.at(0.02));
        let band_height = widgets::line_height(layout.content() * 0.75) + layout.at(0.025);
        let inner = 2.0 * half - 2.0 * pad;

        // The column, from its own top downwards.
        let mut column: Vec<(usize, RowKind, Option<Part>, f32)> = Vec::new();
        for (index, element) in self.elements.iter().enumerate() {
            let label = |text: &str, column: &mut Vec<_>| {
                if !text.trim().is_empty() {
                    let line = widgets::fit(text, label_scale, inner);
                    column.push((index, RowKind::Label(line), None, widgets::line_height(label_scale)));
                }
            };
            match element {
                FormElement::Text(text) => {
                    let lines = wrap_to(text, inner, text_scale);
                    // Scroll a long paragraph a line at a time. A single
                    // row taller than the viewport can never be wholly visible.
                    for line in lines {
                        column.push((index, RowKind::Paragraph(vec![line]), None, widgets::line_height(text_scale)));
                    }
                }
                FormElement::Input { label: text, .. } => {
                    label(text, &mut column);
                    column.push((index, RowKind::Field, Some(Part::Field(index)), box_height));
                }
                FormElement::Button { .. } => {
                    column.push((index, RowKind::Button, Some(Part::Button(index)), box_height));
                }
                FormElement::Checkbox { .. } => {
                    column.push((index, RowKind::Tick, Some(Part::Tick(index)), box_height));
                }
                FormElement::Slider { label: text, .. } => {
                    label(text, &mut column);
                    column.push((index, RowKind::Slider, Some(Part::Slider(index)), box_height));
                }
                FormElement::Dropdown { label: text, options, .. } => {
                    label(text, &mut column);
                    column.push((index, RowKind::Choice, Some(Part::Choice(index)), box_height));
                    if self.open_choice == Some(index) {
                        for option in 0..options.len() as u16 {
                            column.push((index, RowKind::Pick(option), Some(Part::Pick(index, option)), box_height));
                        }
                    }
                }
            }
        }
        // A gap between elements, none between an element's own label and
        // its box.
        let mut tops = Vec::with_capacity(column.len());
        let mut y = 0.0;
        for (i, (element, kind, _, height)) in column.iter().enumerate() {
            if i > 0 {
                let previous = column[i - 1].0;
                let own_label = previous == *element && !matches!(kind, RowKind::Paragraph(_));
                y += if own_label { layout.at(0.006) } else if previous == *element { 0.0 } else { gap };
            }
            tops.push(y);
            y += height;
        }
        let column_height = y;

        // The panel, round the column, inside the glass.
        let top_room = 0.95;
        let bottom_room = match (typing, layout.keyboard_top()) {
            (true, Some(keyboard)) => keyboard + 0.02,
            _ => -0.95,
        };
        let wanted = header + band_height + pad * 2.0 + column_height;
        let height = wanted.min(top_room - bottom_room);
        let (y0, y1) = if typing && layout.keyboard_top().is_some() {
            (top_room - height, top_room)
        } else {
            let middle = (top_room + bottom_room) / 2.0;
            (middle - height / 2.0, middle + height / 2.0)
        };
        let panel = Rect::new(-half, y0, half, y1);
        let close = Rect::new(
            half - pad * 0.5 - close_side,
            y1 - header + (header - close_side) / 2.0,
            half - pad * 0.5,
            y1 - (header - close_side) / 2.0,
        );
        let band = Rect::new(-half + widgets::PANEL_BORDER, y1 - header - band_height, half - widgets::PANEL_BORDER, y1 - header);
        let body = Rect::new(-half + pad, y0 + pad, half - pad, band.y0 - pad * 0.5);
        let max_scroll = (column_height - body.height()).max(0.0);

        // The focused box kept on the glass: above the keyboard on a phone,
        // inside the panel anywhere.
        let mut scroll = self.scroll.min(max_scroll);
        if let Some(focus) = self.focus.filter(|_| self.reveal) {
            if let Some(at) = column.iter().position(|(e, kind, _, _)| *e == focus && *kind == RowKind::Field) {
                let (top, bottom) = (tops[at], tops[at] + column[at].3);
                if top < scroll {
                    scroll = top;
                } else if bottom > scroll + body.height() {
                    scroll = (bottom - body.height()).min(max_scroll);
                }
            }
        }

        let rows = column
            .into_iter()
            .zip(tops)
            .filter_map(|((element, kind, part, height), top)| {
                let row_top = body.y1 + scroll - top;
                let rect = Rect::new(body.x0, row_top - height, body.x1, row_top);
                // Only whole rows: half a button is a button whose label is
                // cut and whose hit area is a guess.
                let inside = rect.y1 <= body.y1 + 1e-4 && rect.y0 >= body.y0 - 1e-4;
                inside.then_some(Row { element, kind, rect, part })
            })
            .collect();

        Plan {
            panel,
            close,
            band,
            body,
            rows,
            title_top: y1 - (header - widgets::cap_height(widgets::title_scale() * layout.content())) / 2.0,
            text_scale,
            label_scale,
            max_scroll,
            column: column_height,
            scroll,
        }
    }

    /// Draws the window from a plan this frame made.
    pub fn draw(
        &self,
        p: &mut Painter,
        plan: &Plan,
        cursor: Option<(f32, f32)>,
        language: Language,
        caret: bool,
        layout: widgets::Layout,
    ) {
        let theme = p.theme();
        let hovered = |rect: Rect| cursor.is_some_and(|(x, y)| rect.contains(x, y));

        p.panel(plan.panel);
        // The rim no game screen has. See the module note.
        p.border(plan.panel, layout.at(0.006), SERVER_EDGE);

        // The title, fitted between the left edge and the cross.
        let title_room = (plan.close.x0 - plan.panel.x0 - layout.at(0.06)).max(0.05);
        let title_scale = widgets::fitted_scale(&self.title, widgets::title_scale() * layout.content(), title_room, 0.6);
        p.text(&self.title, plan.panel.x0 + layout.at(0.04), plan.title_top, title_scale, theme.accent);
        p.pressable(
            plan.close,
            "X",
            if hovered(plan.close) { widgets::Press::Hovered } else { widgets::Press::Idle },
            true,
        );

        // The band that says whose window this is.
        p.quad(plan.band, SERVER_BAND);
        let band_scale = layout.content() * 0.75;
        let words = format!("{}: {}", language.text(Msg::ServerWindowBadge), self.from);
        let words = widgets::fit(&words, band_scale, plan.band.width() - layout.at(0.04));
        // Light writing whatever the window is made of: the band is the
        // server's own dark blue, not the page.
        p.label_left(plan.band, &words, layout.at(0.02), band_scale, crate::ui::style::ink_on(crate::ui::style::Ink::Text, false));

        for row in &plan.rows {
            let element = &self.elements[row.element];
            match (&row.kind, element) {
                (RowKind::Paragraph(lines), _) => {
                    let mut y = row.rect.y1;
                    for line in lines {
                        p.text(line, row.rect.x0, y, plan.text_scale, theme.ink);
                        y -= widgets::line_height(plan.text_scale);
                    }
                }
                (RowKind::Label(text), _) => {
                    p.text(text, row.rect.x0, row.rect.y1, plan.label_scale, theme.ink_dim);
                }
                (RowKind::Field, FormElement::Input { kind, .. }) => {
                    let focused = self.focus == Some(row.element);
                    let Some(text) = self.text(row.element) else { continue };
                    if *kind == InputKind::Secret {
                        // Stars, one a character, and the caret where it is
                        // among them: the length is visible to whoever is
                        // holding the phone, the password is not.
                        let masked = super::menu::masked(text);
                        p.text_field(row.rect, &masked, "", focused, focused && caret);
                    } else {
                        p.text_field(row.rect, text, "", focused, focused && caret);
                    }
                }
                (RowKind::Button, FormElement::Button { label }) => {
                    let press = if hovered(row.rect) { widgets::Press::Hovered } else { widgets::Press::Idle };
                    p.pressable(row.rect, label, press, true);
                }
                (RowKind::Tick, FormElement::Checkbox { label, .. }) => {
                    let side = row.rect.height();
                    let tick = Rect::new(row.rect.x0, row.rect.y0, row.rect.x0 + side, row.rect.y1);
                    p.well(tick, theme.field);
                    if matches!(self.slots[row.element], Slot::Tick(true)) {
                        p.label_in(tick, "X", widgets::button_label_scale(tick, "X", layout.content()), theme.accent);
                    }
                    if hovered(row.rect) {
                        p.border(row.rect, layout.at(0.003), theme.light);
                    }
                    let room = row.rect.width() - side - layout.at(0.03);
                    let scale = widgets::fitted_scale(label, plan.label_scale, room, 0.6);
                    let words = Rect::new(tick.x1, row.rect.y0, row.rect.x1, row.rect.y1);
                    p.label_left(words, label, layout.at(0.02), scale, theme.ink);
                }
                (RowKind::Slider, FormElement::Slider { min, max, .. }) => {
                    let Slot::Value(value) = self.slots[row.element] else { continue };
                    let track = slider_track(row.rect, layout.content());
                    p.well(track, theme.field);
                    let along = ((value - min) / (max - min)).clamp(0.0, 1.0);
                    let knob_x = track.x0 + along * track.width();
                    let knob = Rect::centred(knob_x, row.rect.centre_y(), layout.at(0.03), row.rect.height() * 0.8);
                    p.pressable(knob, "", widgets::Press::Idle, true);
                    let reading = Rect::new(track.x1 + layout.at(0.02), row.rect.y0, row.rect.x1, row.rect.y1);
                    let shown = value.to_string();
                    p.label_in(reading, &shown, plan.label_scale, theme.ink);
                }
                (RowKind::Choice, FormElement::Dropdown { options, .. }) => {
                    let Slot::Choice(chosen) = self.slots[row.element] else { continue };
                    p.well(row.rect, theme.field);
                    if hovered(row.rect) {
                        p.border(row.rect, layout.at(0.003), theme.light);
                    }
                    let open = self.open_choice == Some(row.element);
                    let word = options.get(chosen as usize).map(String::as_str).unwrap_or("");
                    let shown = format!("{word}  {}", if open { "^" } else { "v" });
                    let shown = widgets::fit(&shown, plan.label_scale, row.rect.width() - layout.at(0.04));
                    p.label_left(row.rect, &shown, layout.at(0.02), plan.label_scale, theme.ink);
                }
                (RowKind::Pick(option), FormElement::Dropdown { options, .. }) => {
                    let chosen = matches!(self.slots[row.element], Slot::Choice(c) if c == *option);
                    let press = if hovered(row.rect) || chosen { widgets::Press::Hovered } else { widgets::Press::Idle };
                    p.pressable(row.rect, options.get(*option as usize).map(String::as_str).unwrap_or(""), press, true);
                }
                _ => {}
            }
        }

        // More above or below: a thin bar down the right edge, so a column
        // that does not fit says so.
        if plan.max_scroll > 0.0 {
            let lane = Rect::new(plan.panel.x1 - layout.at(0.025), plan.body.y0, plan.panel.x1 - layout.at(0.012), plan.body.y1);
            p.quad(lane, theme.well);
            let shown = plan.body.height() / plan.column.max(1e-6);
            let at = plan.scroll / plan.column.max(1e-6);
            let thumb = Rect::new(
                lane.x0,
                lane.y1 - (at + shown) * lane.height(),
                lane.x1,
                lane.y1 - at * lane.height(),
            );
            p.quad(thumb, SERVER_EDGE);
        }
    }
}

#[cfg(test)]
#[path = "server_form_tests.rs"]
mod tests;

fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let value = value.clamp(min, max);
    let regular = (min + ((value - min) / step).round() * step).clamp(min, max);
    if max - value < (regular - value).abs() { max } else { regular }
}
