//! The window: the list with its settings, or during a run what is being typed. It only draws and
//! edits. What has to be done outside the window is returned as an `Act`.

use crate::{
    fonts::Extra,
    model::{self, Order, Settings, is_text},
    run::{Shown, Status},
    windows::key_name,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, Context, CornerRadius, CursorIcon, DragValue,
    EventFilter, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, Key, Layout, Margin,
    Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Theme,
    Ui, UiBuilder, Visuals, WidgetInfo, WidgetText,
    accesskit::{Live, Role},
    pos2,
    text::{CCursor, LayoutJob, TextWrapping},
    vec2,
};
use std::ops::RangeInclusive;

pub const SIZE: [f32; 2] = [460.0, 640.0];
pub const LEAST_SIZE: [f32; 2] = [400.0, 450.0];
const WIDEST: f32 = 560.0;
const MARGIN: f32 = 24.0;
const ROW: f32 = 52.0;
/// The list never gets lower than this: a row and a half, to show that there is more.
const LEAST_LIST: f32 = 78.0;
/// In seconds. The longest time between two clicks that Windows has as its usual one.
const DOUBLE_CLICK: f64 = 0.5;
/// Room for the ring of the keyboard focus.
const RING: f32 = 4.0;

#[derive(Clone, Copy)]
pub struct Palette {
    back: Color32,
    card: Color32,
    ink: Color32,
    quiet: Color32,
    line: Color32,
    soft: Color32,
    go: Color32,
    on_go: Color32,
    stop: Color32,
    on_stop: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const LIGHT: Palette = Palette {
    back: rgb(0xF5F7FA),
    card: rgb(0xFFFFFF),
    ink: rgb(0x1C2430),
    quiet: rgb(0x566072),
    line: rgb(0x7F8A9A),
    soft: rgb(0xE6EAF0),
    go: rgb(0x1A5FD0),
    on_go: rgb(0xFFFFFF),
    stop: rgb(0xB3372A),
    on_stop: rgb(0xFFFFFF),
};

const DARK: Palette = Palette {
    back: rgb(0x1B1E24),
    card: rgb(0x282C35),
    ink: rgb(0xF0F2F5),
    quiet: rgb(0xB6BECA),
    line: rgb(0x7D8798),
    soft: rgb(0x363C47),
    go: rgb(0x8AB4FF),
    on_go: rgb(0x0F1A2E),
    stop: rgb(0xFF9C8C),
    on_stop: rgb(0x2B0D06),
};

fn palette(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

fn bold(size: f32) -> FontId {
    FontId::new(size, strong())
}

pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let files: [(_, &str, &'static [u8]); 2] = [
        (FontFamily::Proportional, "normal", include_bytes!("../assets/Nunito-SemiBold.ttf")),
        (strong(), "bold", include_bytes!("../assets/Nunito-ExtraBold.ttf")),
    ];
    for (family, name, data) in files {
        fonts.font_data.insert(name.into(), FontData::from_static(data).into());
        let names = [name.to_owned()].into_iter().chain(fallback.iter().cloned()).collect();
        fonts.families.insert(family, names);
    }
    fonts
}

pub fn set_up(ctx: &Context) {
    ctx.set_fonts(fonts());
    for (theme, colors, visuals) in
        [(Theme::Light, LIGHT, Visuals::light()), (Theme::Dark, DARK, Visuals::dark())]
    {
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals;
            let v = &mut style.visuals;
            v.override_text_color = Some(colors.ink);
            v.weak_text_color = Some(colors.quiet);
            v.panel_fill = colors.back;
            v.window_fill = colors.card;
            v.text_edit_bg_color = Some(colors.card);
            v.selection.bg_fill = colors.go.gamma_multiply(0.35);
            v.selection.stroke = Stroke::new(2.0, colors.go);
            for widget in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                widget.corner_radius = CornerRadius::same(10);
                widget.bg_stroke = Stroke::new(1.5, colors.line);
                widget.fg_stroke = Stroke::new(1.5, colors.ink);
                widget.bg_fill = colors.card;
                widget.weak_bg_fill = colors.card;
                widget.expansion = 0.0;
            }
            v.widgets.hovered.weak_bg_fill = colors.soft;
            // Always in sight, as a sign that there is more.
            style.spacing.scroll.dormant_handle_opacity = 0.6;
            style.spacing.item_spacing = vec2(8.0, 0.0);
            style.text_styles.insert(TextStyle::Body, FontId::proportional(16.0));
            style.text_styles.insert(TextStyle::Button, FontId::proportional(16.0));
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Start,
    Stop,
    /// Waits for the new start and stop key.
    ChooseKey,
    KeepKey,
    /// "More options" was opened or closed.
    Options(bool),
}

/// What is around the settings at this moment.
#[derive(Default)]
pub struct Around {
    pub status: Option<Status>,
    pub notice: Option<String>,
    pub choosing_key: bool,
}

#[derive(Default)]
pub struct View {
    new_text: String,
    /// One for each text, so that a row keeps its cursor and its undo when it moves.
    ids: Vec<u64>,
    last_id: u64,
    /// The last one at the end.
    removed: Vec<(usize, String)>,
    /// When a text was last removed or brought back.
    clicked: Option<f64>,
    /// How high everything below the list is, measured in the last frame.
    below: f32,
    /// When the run on the screen began or ended.
    switched: Option<f64>,
    was_running: bool,
    extra: Extra,
}

impl View {
    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings, around: &Around) -> Option<Act> {
        self.follow(settings);
        let texts =
            settings.texts.iter().chain([&self.new_text]).chain(&around.notice).map(String::as_str);
        self.extra.cover(ui.ctx(), texts);
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, palette(ui).back);
        let width = (all.width() - 2.0 * MARGIN).min(WIDEST);
        let area = Rect::from_center_size(all.center(), vec2(width, all.height()));
        let start =
            area.with_min_y(area.bottom() - MARGIN - 62.0).with_max_y(area.bottom() - MARGIN);
        let main = area.with_min_y(area.top() + 18.0).with_max_y(start.top() - 12.0);
        let key = key_name(settings.key);
        let colors = palette(ui);
        let now = ui.input(|input| input.time);
        if self.was_running != around.status.is_some() {
            self.was_running = !self.was_running;
            self.switched = Some(now);
            // Someone who uses the keyboard can go on with the button that takes the place of the other.
            let names = if self.was_running { ["Start", "Stop"] } else { ["Stop", "Start"] };
            let [before, after] = names.map(Id::unique);
            ui.memory_mut(|memory| {
                if memory.has_focus(before) {
                    memory.request_focus(after);
                }
            });
        }
        // Start and Stop are in the same place, and the second click of a double click is not for the other.
        let meant = self.switched.is_none_or(|switched| now - switched >= DOUBLE_CLICK);
        if let Some(status) = &around.status {
            running(ui, main, status);
            let stop = big_button(ui, start, "Stop", &key, colors.stop, colors.on_stop, true);
            return (stop && meant).then_some(Act::Stop);
        }
        let act = self.edit(ui, main, settings, around);
        let ready = settings.has_text() || self.pending().is_some();
        let clicked = big_button(ui, start, "Start", &key, colors.go, colors.on_go, ready);
        if clicked && meant { Some(Act::Start) } else { act }
    }

    /// A text that someone wrote and didn't add yet. A run types it as well.
    pub fn pending(&self) -> Option<&str> {
        is_text(&self.new_text).then_some(self.new_text.as_str())
    }

    pub fn add_pending(&mut self, settings: &mut Settings) {
        if self.pending().is_some() {
            let text = std::mem::take(&mut self.new_text);
            self.insert(settings, usize::MAX, text);
            self.removed.clear();
        }
    }

    /// Someone starts over with what is in the list, so what was removed is gone.
    pub fn forget_removed(&mut self) {
        self.removed.clear();
    }

    fn follow(&mut self, settings: &Settings) {
        while self.ids.len() < settings.texts.len() {
            let id = self.new_id();
            self.ids.push(id);
        }
        self.ids.truncate(settings.texts.len());
    }

    fn new_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    fn insert(&mut self, settings: &mut Settings, at: usize, text: String) {
        let id = self.new_id();
        let at = at.min(settings.texts.len());
        settings.texts.insert(at, text);
        self.ids.insert(at, id);
    }

    fn edit(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        settings: &mut Settings,
        around: &Around,
    ) -> Option<Act> {
        let mut act = None;
        // Some room beside the content, for the ring and the scroll bar.
        let outside = area.expand2(vec2(MARGIN - 6.0, 0.0));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(outside));
        ui.set_clip_rect(outside.expand2(vec2(0.0, RING)));
        ScrollArea::vertical().id_salt("all").auto_shrink(false).show(&mut ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(MARGIN as i8 - 6, RING as i8)).show(
                ui,
                |ui| {
                    ui.set_width(area.width());
                    let top = ui.cursor().top();
                    ui.label(RichText::new("My texts").font(bold(24.0)));
                    ui.add_space(12.0);
                    self.add_row(ui, settings);
                    ui.add_space(14.0);
                    if let Some(notice) = &around.notice {
                        bar(ui, |ui| {
                            let label = ui.add(egui::Label::new(notice).wrap());
                            announce(ui, &label);
                        });
                        ui.add_space(14.0);
                    }
                    let above = ui.cursor().top() - top;
                    let room = area.height() - 2.0 * RING - above - self.below;
                    self.list(ui, settings, room.max(LEAST_LIST));
                    let list_end = ui.cursor().top();
                    // Below the list, so that the texts stay in their place.
                    self.undo(ui, settings);
                    ui.add_space(14.0);
                    act = self.settings(ui, settings, around);
                    self.below = ui.cursor().top() - list_end;
                },
            );
        });
        act
    }

    fn add_row(&mut self, ui: &mut Ui, settings: &mut Settings) {
        let colors = palette(ui);
        ui.horizontal(|ui| {
            let field = TextEdit::singleline(&mut self.new_text)
                .id(Id::unique("new text"))
                .font(FontId::proportional(17.0))
                .hint_text(RichText::new("Write a new text").color(colors.quiet))
                .margin(vec2(14.0, 13.0));
            let field = ui.add_sized([ui.available_width() - 80.0, 50.0], field);
            ui.ctx().accesskit_node_builder(field.id, |node| node.set_label("New text"));
            ring(ui, &field);
            let enter = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let text = RichText::new("Add").font(bold(16.0));
            let button = Button::new(text).fill(colors.soft).stroke(Stroke::NONE);
            let button = ui.add_sized([72.0, 50.0], button);
            ring(ui, &button);
            if enter || button.clicked() {
                if self.pending().is_some() {
                    self.add_pending(settings);
                    ui.data_mut(|data| data.insert_temp(Id::unique("to the end"), true));
                }
                field.request_focus();
            }
        });
    }

    fn undo(&mut self, ui: &mut Ui, settings: &mut Settings) {
        if self.removed.is_empty() {
            return;
        }
        ui.add_space(14.0);
        let button = bar(ui, |ui| {
            let layout = Layout::right_to_left(Align::Center);
            let button = ui.with_layout(layout, |ui| {
                let button = quiet_button(ui, "Undo", palette(ui).ink);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let label = ui.label("Text removed.");
                    announce(ui, &label);
                });
                button
            });
            button.inner
        });
        if button.clicked()
            && self.is_meant(ui)
            && let Some((at, text)) = self.removed.pop()
        {
            self.insert(settings, at, text);
            if button.has_focus() && self.removed.is_empty() {
                self.focus_on_cross(ui, at);
            }
        }
    }

    /// Whether a click on a cross or on "Undo" isn't the second one of a double click. The list has moved by
    /// then, so that one would be for another text.
    fn is_meant(&mut self, ui: &Ui) -> bool {
        let now = ui.input(|input| input.time);
        let meant = self.clicked.is_none_or(|clicked| now - clicked >= DOUBLE_CLICK);
        if meant {
            self.clicked = Some(now);
        }
        meant
    }

    /// For someone who uses the keyboard, when the text that they were at is gone or back.
    fn focus_on_cross(&self, ui: &Ui, at: usize) {
        let cross = self.ids.get(at).or(self.ids.last()).map(|&id| cross_id(id));
        let next = cross.unwrap_or(Id::unique("new text"));
        ui.memory_mut(|memory| memory.request_focus(next));
    }

    fn list(&mut self, ui: &mut Ui, settings: &mut Settings, room: f32) {
        let colors = palette(ui);
        if settings.texts.is_empty() {
            let (area, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), ROW * 1.3), Sense::hover());
            ui.painter().rect_filled(area, 12, colors.card);
            let place = pos2(area.left() + 16.0, area.center().y);
            let font = FontId::proportional(16.0);
            let text = "Your texts appear here.";
            ui.painter().text(place, Align2::LEFT_CENTER, text, font, colors.quiet);
            return;
        }
        let height = ROW * settings.texts.len() as f32;
        let (card, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), height.min(room)), Sense::hover());
        ui.painter().rect_filled(card, 12, colors.card);
        let to_end = ui.data_mut(|data| data.remove_temp::<bool>(Id::unique("to the end")));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(card));
        ui.set_clip_rect(card.intersect(ui.clip_rect()));
        ScrollArea::vertical().id_salt("list").auto_shrink(false).show(&mut ui, |ui| {
            let top = ui.cursor().top();
            let (mut remove, mut moved) = (None, None);
            for at in 0..settings.texts.len() {
                let (area, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                let last = at + 1 == settings.texts.len();
                match self.row(ui, area, at, last, &mut settings.texts[at], top) {
                    Some(Change::Remove) => remove = Some(at),
                    Some(Change::MoveTo(to)) => moved = Some((at, to)),
                    None => {}
                }
            }
            if to_end.is_some() {
                ui.scroll_to_cursor(Some(Align::BOTTOM));
            }
            if let Some(at) = remove {
                if self.is_meant(ui) {
                    self.removed.push((at, settings.texts.remove(at)));
                    let cross = cross_id(self.ids.remove(at));
                    if ui.memory(|memory| memory.has_focus(cross)) {
                        self.focus_on_cross(ui, at);
                    }
                }
            } else if let Some((from, to)) = moved {
                let to = to.min(settings.texts.len() - 1);
                let (text, id) = (settings.texts.remove(from), self.ids.remove(from));
                settings.texts.insert(to, text);
                self.ids.insert(to, id);
                self.removed.clear();
                ui.ctx().request_repaint();
            }
        });
    }

    fn row(
        &self,
        ui: &mut Ui,
        area: Rect,
        at: usize,
        last: bool,
        text: &mut String,
        top: f32,
    ) -> Option<Change> {
        let colors = palette(ui);
        let id = Id::unique(("text", self.ids[at]));
        let number = at + 1;
        let mut change = None;

        let grip = area.with_max_x(area.left() + 46.0);
        let handle = ui.interact(grip, id.with("move"), Sense::click_and_drag());
        handle.widget_info(|| {
            let name = format!("Move text {number}: drag, or press the up and down arrows");
            WidgetInfo::labeled(Role::Button, true, name)
        });
        if handle.clicked() {
            handle.request_focus();
        }
        if handle.dragged() {
            ui.painter().rect_filled(area, 0.0, colors.soft);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(pointer) = handle.interact_pointer_pos() {
                let to = ((pointer.y - top) / ROW).floor().max(0.0) as usize;
                if to != at && !(last && to > at) {
                    change = Some(Change::MoveTo(to));
                }
                // Close to the edge, the list scrolls along.
                ui.scroll_to_rect(Rect::from_center_size(pointer, vec2(1.0, ROW)), None);
            }
        } else if handle.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if handle.has_focus() {
            let filter = EventFilter { vertical_arrows: true, ..Default::default() };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(handle.id, filter));
            let (up, down) =
                ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
            if up && at > 0 {
                change = Some(Change::MoveTo(at - 1));
                ui.scroll_to_rect(area.translate(vec2(0.0, -ROW)), None);
            } else if down && !last {
                change = Some(Change::MoveTo(at + 1));
                ui.scroll_to_rect(area.translate(vec2(0.0, ROW)), None);
            }
            inner_ring(ui, &handle, grip);
        }
        if handle.hovered() || handle.dragged() || handle.has_focus() {
            for (x, y) in
                [(-3.5, -6.0), (3.5, -6.0), (-3.5, 0.0), (3.5, 0.0), (-3.5, 6.0), (3.5, 6.0)]
            {
                ui.painter().circle_filled(grip.center() + vec2(x, y), 1.8, colors.quiet);
            }
        } else {
            let font = FontId::proportional(16.0);
            ui.painter().text(grip.center(), Align2::CENTER_CENTER, number, font, colors.quiet);
        }
        handle.on_hover_text("Drag to change the order");

        let cross = area.with_min_x(area.right() - 50.0);
        let place = area.with_min_x(grip.right()).with_max_x(cross.left());
        // While nobody edits it, a text that is too long ends with "…".
        let mut short = None;
        if !ui.memory(|memory| memory.has_focus(id)) {
            let mut job =
                LayoutJob::simple_singleline(text.clone(), FontId::proportional(17.0), colors.ink);
            job.wrap = TextWrapping::truncate_at_width(place.width());
            short = Some(ui.painter().layout_job(job)).filter(|galley| galley.elided);
        }
        let ink = if short.is_some() { Color32::TRANSPARENT } else { colors.ink };
        let field = TextEdit::singleline(text)
            .id(id)
            .text_color(ink)
            .frame(Frame::NONE)
            .font(FontId::proportional(17.0))
            .align(Align2::LEFT_CENTER)
            .margin(Margin::ZERO);
        let field = ui.put(place, field.desired_width(place.width()).min_size(place.size()));
        ui.ctx().accesskit_node_builder(field.id, |node| node.set_label(format!("Text {number}")));
        if let Some(short) = short {
            let at = Align2::LEFT_CENTER.align_size_within_rect(short.size(), place);
            ui.painter().galley(at.min, short, colors.ink);
        }
        if field.has_focus() {
            inner_ring(ui, &field, place.expand2(vec2(6.0, 0.0)));
        }

        let button = ui.interact(cross, cross_id(self.ids[at]), Sense::click());
        button.widget_info(|| {
            WidgetInfo::labeled(Role::Button, true, format!("Remove text {number}"))
        });
        let ink = if button.hovered() { colors.ink } else { colors.quiet };
        if button.hovered() {
            ui.painter().rect_filled(cross.shrink(7.0), 8, colors.soft);
        }
        for side in [-5.0, 5.0] {
            let c = cross.center();
            let line = [c + vec2(-side, -5.0), c + vec2(side, 5.0)];
            ui.painter().line_segment(line, Stroke::new(2.0, ink));
        }
        if button.has_focus() {
            inner_ring(ui, &button, cross);
        }
        if button.clicked() {
            change = Some(Change::Remove);
        }
        if !last {
            let y = area.bottom() - 0.5;
            ui.painter().hline(area.x_range(), y, Stroke::new(1.0, colors.soft));
        }
        change
    }

    fn settings(&self, ui: &mut Ui, settings: &mut Settings, around: &Around) -> Option<Act> {
        let mut act = None;
        ui.horizontal(|ui| {
            ui.set_min_height(42.0);
            let label = ui.label("Type one every");
            let field =
                number(ui, &mut settings.every, model::EVERY, 84.0, "").labelled_by(label.id);
            ring(ui, &field);
            ui.label(if settings.every == 1 { "second" } else { "seconds" });
        });
        ui.add_space(12.0);
        checkbox(ui, &mut settings.enter, "Press Enter after each text");
        ui.add_space(8.0);
        if more_button(ui, settings.more).clicked() {
            settings.more = !settings.more;
            act = Some(Act::Options(settings.more));
        }
        if !settings.more {
            return act;
        }
        option(ui, "Order", |ui| {
            let name = |order| match order {
                Order::TopToBottom => "Top to bottom",
                Order::Random => "Random",
            };
            ui.spacing_mut().button_padding = vec2(12.0, 11.0);
            let response = ComboBox::from_id_salt("order")
                .selected_text(name(settings.order))
                .width(FIELD)
                .show_ui(ui, |ui| {
                    for order in [Order::TopToBottom, Order::Random] {
                        ui.selectable_value(&mut settings.order, order, name(order));
                    }
                });
            response.response
        });
        option(ui, "Stop after this many texts", |ui| {
            number(ui, &mut settings.stop_after, model::STOP_AFTER, FIELD, "never")
        });
        option(ui, "Letters per second", |ui| {
            number(ui, &mut settings.speed, model::SPEED, FIELD, "")
        });
        option(ui, "Countdown in seconds", |ui| {
            number(ui, &mut settings.countdown, model::COUNTDOWN, FIELD, "off")
        });
        option(ui, KEY, |ui| {
            let text = if around.choosing_key { "Press a key" } else { &key_name(settings.key) };
            let button = ui.add_sized([FIELD, 42.0], Button::new(text));
            ui.ctx().accesskit_node_builder(button.id, |node| {
                node.set_label(format!("{KEY}: {text}"));
            });
            if around.choosing_key {
                let line = Stroke::new(2.5, palette(ui).go);
                ui.painter().rect_stroke(button.rect, 10, line, StrokeKind::Inside);
            }
            if button.clicked() {
                act = Some(if around.choosing_key { Act::KeepKey } else { Act::ChooseKey });
            }
            button
        });
        act
    }
}

/// How wide a field under "More options" is, and how high all of them are.
const FIELD: f32 = 150.0;
pub const OPTIONS: f32 = 5.0 * 52.0;

const KEY: &str = "Start and stop key";

/// The cross of the text with this number from `View::ids`.
fn cross_id(id: u64) -> Id {
    Id::unique(("remove", id))
}

/// Something to read above or below the list.
fn bar<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    let frame = Frame::new().fill(palette(ui).soft).corner_radius(10);
    let shown = frame.inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.set_min_height(32.0);
            content(ui)
        })
    });
    shown.inner.inner
}

enum Change {
    Remove,
    MoveTo(usize),
}

fn option(ui: &mut Ui, name: &str, field: impl FnOnce(&mut Ui) -> Response) {
    ui.allocate_ui(vec2(ui.available_width(), 42.0), |ui| {
        ui.horizontal_centered(|ui| {
            ui.set_min_height(42.0);
            let label = ui.label(name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let field = field(ui);
                ring(ui, &field);
                // A button has no value to announce, so it says what it is for itself.
                if name != KEY {
                    field.labelled_by(label.id);
                }
            });
        });
    });
    ui.add_space(10.0);
}

/// A field for a number. `zero` is what 0 is called.
fn number(
    ui: &mut Ui,
    value: &mut u32,
    range: RangeInclusive<u32>,
    width: f32,
    zero: &'static str,
) -> Response {
    let field = DragValue::new(value)
        .range(range)
        .speed(0.1)
        .custom_formatter(move |value, _| {
            if value == 0.0 && !zero.is_empty() { zero.into() } else { format!("{value:.0}") }
        })
        .custom_parser(move |text| {
            let text = text.trim();
            let is_zero = text.is_empty() || text.eq_ignore_ascii_case(zero);
            if !zero.is_empty() && is_zero { Some(0.0) } else { text.parse().ok() }
        });
    ui.add_sized([width, 42.0], field).on_hover_text("Click to type a number, or drag")
}

fn checkbox(ui: &mut Ui, on: &mut bool, name: &str) {
    let colors = palette(ui);
    let text = WidgetText::from(name).into_galley(ui, None, f32::INFINITY, TextStyle::Body);
    let size = vec2(30.0 + text.size().x, 36.0);
    let (area, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, name));
    let square =
        Rect::from_center_size(pos2(area.left() + 10.0, area.center().y), vec2(20.0, 20.0));
    if *on {
        ui.painter().rect_filled(square, 5, colors.go);
        let c = square.center();
        let points = vec![c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0), c + vec2(5.0, -4.0)];
        ui.painter().line(points, Stroke::new(2.5, colors.on_go));
    } else {
        let line = Stroke::new(1.5, colors.line);
        ui.painter().rect(square, 5, colors.card, line, StrokeKind::Inside);
    }
    let place = pos2(area.left() + 30.0, area.center().y - text.size().y / 2.0);
    ui.painter().galley(place, text, colors.ink);
    ring(ui, &response);
}

fn more_button(ui: &mut Ui, open: bool) -> Response {
    let colors = palette(ui);
    let name = if open { "Fewer options" } else { "More options" };
    let font = FontId::proportional(16.0);
    let text = ui.painter().layout_no_wrap(name.into(), font, colors.quiet);
    let (area, response) = ui.allocate_exact_size(vec2(text.size().x + 24.0, 40.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let ink = if response.hovered() { colors.ink } else { colors.quiet };
    let c = pos2(area.right() - 8.0, area.center().y + 1.0);
    let y = if open { -2.5 } else { 2.5 };
    let points = vec![c + vec2(-5.0, -y), c + vec2(0.0, y), c + vec2(5.0, -y)];
    ui.painter().line(points, Stroke::new(2.0, ink));
    let place = pos2(area.left(), area.center().y - text.size().y / 2.0);
    ui.painter().galley_with_override_text_color(place, text, ink);
    ring(ui, &response);
    response
}

fn quiet_button(ui: &mut Ui, name: &str, ink: Color32) -> Response {
    let text = RichText::new(name).font(bold(16.0)).color(ink).underline();
    let button = ui.add(Button::new(text).fill(Color32::TRANSPARENT).stroke(Stroke::NONE));
    ring(ui, &button);
    button
}

fn big_button(
    ui: &mut Ui,
    area: Rect,
    name: &str,
    key: &str,
    fill: Color32,
    ink: Color32,
    enabled: bool,
) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(area, Id::unique(name), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, format!("{name}, {key}")));
    let fade = |color: Color32| {
        let amount = if !enabled {
            0.5
        } else if response.hovered() {
            0.9
        } else {
            1.0
        };
        color.gamma_multiply(amount)
    };
    ui.painter().rect_filled(area, 14, fade(fill));
    let mut text = LayoutJob::simple_singleline(name.into(), bold(21.0), ink);
    text.append(key, 8.0, egui::TextFormat { valign: Align::Center, ..format(bold(15.0), ink) });
    let text = ui.painter().layout_job(text);
    let place = Align2::CENTER_CENTER.align_size_within_rect(text.size(), area);
    ui.painter().galley(place.min, text, ink);
    ring(ui, &response);
    response.clicked()
}

fn format(font: FontId, color: Color32) -> egui::TextFormat {
    egui::TextFormat::simple(font, color)
}

fn running(ui: &mut Ui, area: Rect, status: &Status) {
    let colors = palette(ui);
    let (big, say) = match status.shown {
        Shown::Countdown(left) => (left.to_string(), "Click where the text should go".into()),
        Shown::Choose => ("Ready".into(), "Click where the text should go".into()),
        Shown::Typing => ("Typing".into(), format!("Text {} of {}", status.number, status.of)),
        Shown::Waiting(1) => ("1".into(), "second until the next text".into()),
        Shown::Waiting(left) => (left.to_string(), "seconds until the next text".into()),
        Shown::OtherWindow => ("Paused".into(), "Go back to the window that it types into".into()),
        Shown::Modifier => {
            ("Paused".into(), "Let go of Ctrl, Alt, Shift or the Windows key".into())
        }
    };
    let mut ui =
        ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Center)));
    // In the middle, but a long text needs all of a low window.
    let above = ((area.height() - 290.0) / 2.0).min(area.height() - 340.0);
    ui.add_space(above.max(0.0));
    ui.label(RichText::new(big).font(bold(64.0)));
    ui.add_space(4.0);
    let say = ui.label(RichText::new(say).size(18.0));
    // Not the seconds above it, which would never stop.
    announce(&ui, &say);
    ui.add_space(22.0);
    Frame::new().fill(colors.card).corner_radius(12).inner_margin(16).show(&mut ui, |ui| {
        ui.set_width(area.width() - 32.0);
        ScrollArea::vertical().max_height(96.0).show(ui, |ui| {
            let mut text = LayoutJob::default();
            text.append(&status.done, 0.0, format(bold(18.0), colors.ink));
            text.append(&status.rest, 0.0, format(FontId::proportional(18.0), colors.quiet));
            text.wrap.max_width = ui.available_width();
            let text = ui.painter().layout_job(text);
            let now = text.pos_from_cursor(CCursor::new(status.done.chars().count()));
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                let label = ui.label(text);
                // A long text scrolls along with the letters.
                ui.scroll_to_rect(now.translate(label.rect.min.to_vec2()), None);
            });
        });
    });
    ui.add_space(14.0);
    let sent = match status.sent {
        1 => "1 text typed".into(),
        sent => format!("{sent} texts typed"),
    };
    ui.label(RichText::new(sent).color(colors.quiet));
}

/// Lets a screen reader say this whenever it changes.
fn announce(ui: &Ui, label: &Response) {
    ui.ctx().accesskit_node_builder(label.id, |node| node.set_live(Live::Polite));
}

/// Scrolls to a control when it gets the keyboard focus, and not after that, so that the mouse can scroll on.
fn show_focused(response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}

/// Shows which control has the keyboard focus.
fn ring(ui: &Ui, response: &Response) {
    if response.has_focus() {
        show_focused(response);
        let line = Stroke::new(2.5, palette(ui).go);
        ui.painter().rect_stroke(response.rect.expand(2.0), 12, line, StrokeKind::Middle);
    }
}

/// The same inside the list, which cuts off what sticks out.
fn inner_ring(ui: &Ui, response: &Response, area: Rect) {
    show_focused(response);
    let line = Stroke::new(2.5, palette(ui).go);
    ui.painter().rect_stroke(area.shrink(3.0), 8, line, StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |color: Color32| {
            let part = |value: u8| {
                let value = f32::from(value) / 255.0;
                if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(color.r()) + 0.7152 * part(color.g()) + 0.0722 * part(color.b())
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_and_edges_stand_out() {
        for p in [LIGHT, DARK] {
            for back in [p.back, p.card, p.soft] {
                assert!(contrast(p.ink, back) >= 4.5 && contrast(p.quiet, back) >= 4.5);
            }
            assert!(contrast(p.on_go, p.go) >= 4.5 && contrast(p.on_stop, p.stop) >= 4.5);
            for (a, b) in [(p.line, p.card), (p.line, p.back), (p.go, p.back), (p.go, p.card)] {
                assert!(contrast(a, b) >= 3.0, "{a:?} on {b:?}: {}", contrast(a, b));
            }
        }
    }
}
