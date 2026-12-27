#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{Context, Ui, ViewportBuilder, ViewportCommand, pos2, vec2};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use typework::{
    controls::{Controls, Outcome},
    log,
    model::Settings,
    run::End,
    store,
    ui::{self, Act, Around, View},
    windows::{self, Event},
};

const SAVE_AFTER: Duration = Duration::from_millis(500);

fn main() -> eframe::Result {
    // A copy for testing runs beside the usual one.
    let test = std::env::var_os("TYPEWORK_DIR").is_some();
    let title = if test { "Typework test" } else { "Typework" };
    if !windows::is_first(title) {
        return Ok(());
    }
    log::start(&store::folder());
    log::write(concat!("Typework ", env!("CARGO_PKG_VERSION"), " started"));
    let icon = include_bytes!("../assets/typework.png");
    let viewport = ViewportBuilder::default()
        .with_title(title)
        .with_icon(eframe::icon_data::from_png_bytes(icon).unwrap_or_default())
        .with_inner_size(ui::SIZE)
        .with_min_inner_size(ui::LEAST_SIZE);
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let result = eframe::run_native(
        title,
        options,
        Box::new(|creation| {
            ui::set_up(&creation.egui_ctx);
            windows::hear_own_window();
            Ok(Box::new(App::new(&creation.egui_ctx)))
        }),
    );
    if let Err(error) = &result {
        log::write(&format!("The window doesn't work: {error}"));
        windows::alert(&format!(
            "Typework can't open its window: {error}\n\nIt needs a graphics driver with OpenGL 2.0 or newer, \
             which a virtual machine or a remote connection may not have."
        ));
    }
    result
}

struct App {
    folder: PathBuf,
    settings: Settings,
    /// What is on disk.
    saved: Settings,
    /// What the next run uses, together with a text that isn't added yet.
    passed_on: Settings,
    pending: Option<String>,
    /// When the settings last changed, if that isn't saved yet.
    changed: Option<Instant>,
    /// The file is there but can't be read, so it stays as it is.
    keep_file: bool,
    controls: Controls,
    events: Receiver<Event>,
    view: View,
    around: Around,
    /// A message that stays true, so it comes back after the others.
    warning: Option<String>,
    /// How much higher the window became for the options. `None` before the first frame.
    grown: Option<f32>,
}

impl App {
    fn new(ctx: &Context) -> Self {
        let folder = store::folder();
        let mut around = Around::default();
        let mut keep_file = false;
        let mut warning = None;
        let settings = match store::load(&folder) {
            Ok((settings, damaged)) => {
                if damaged {
                    log::write("The settings were damaged");
                    around.notice = Some(format!(
                        "Your saved texts could not be read, so the list is empty. The old file is still in {}",
                        folder.display()
                    ));
                }
                settings
            }
            Err(error) => {
                keep_file = true;
                log::write(&format!("The settings can't be read: {error}"));
                warning = Some(format!(
                    "Your saved texts can't be opened now, so nothing is saved until you restart Typework. {error}"
                ));
                Settings::default()
            }
        };
        let repaint = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let controls = Controls::new(settings.clone(), repaint.clone());
        windows::set_key(settings.key);
        let (sender, events) = mpsc::channel();
        let heard = windows::listen({
            let controls = controls.clone();
            move |event| {
                if event == Event::Pressed {
                    controls.toggle();
                } else {
                    let _ = sender.send(event);
                    repaint();
                }
            }
        });
        if let Err(error) = heard {
            log::write(&format!("The start and stop key doesn't work: {error}"));
            warning.get_or_insert(format!("The start and stop key doesn't work: {error}"));
        }
        if warning.is_some() {
            around.notice = warning.clone();
        }
        Self {
            warning,
            grown: None,
            pending: None,
            folder,
            saved: settings.clone(),
            passed_on: settings.clone(),
            settings,
            changed: None,
            keep_file,
            controls,
            events,
            view: View::default(),
            around,
        }
    }

    fn receive(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Pressed => {}
                Event::Chosen(key) => {
                    self.settings.key = key;
                    windows::set_key(key);
                }
                Event::Canceled => {}
                Event::Refused => {
                    let text = "You need that key for typing. Choose another one, such as F8.";
                    self.say(text.into());
                }
            }
        }
        match self.controls.outcome() {
            None | Some(Outcome::Ended(End::Stopped, _)) => {}
            Some(Outcome::Crashed) => {
                self.say(
                    "Something went wrong, so the typing stopped. Start again to go on.".into(),
                );
            }
            Some(Outcome::NoText) => self.say("Write a text first.".into()),
            Some(Outcome::Ended(End::Finished, 1)) => self.say("Finished: 1 text typed.".into()),
            Some(Outcome::Ended(End::Finished, sent)) => {
                self.say(format!("Finished: {sent} texts typed."));
            }
            Some(Outcome::Ended(End::WindowClosed, _)) => {
                self.say("Stopped, because the window that it typed into was closed.".into());
            }
            Some(Outcome::Ended(End::Admin, _)) => self.say(
                "That window runs as administrator, and Windows doesn't let Typework type there."
                    .into(),
            ),
        }
    }

    fn say(&mut self, text: String) {
        self.view.forget_removed();
        self.around.notice = Some(text);
    }

    /// The last message has been read, or isn't true any more.
    fn hush(&mut self) {
        self.around.notice = self.warning.clone();
    }

    /// Returns what went wrong.
    fn save(&mut self) -> Option<String> {
        self.changed = None;
        if self.keep_file || self.settings == self.saved {
            return None;
        }
        match store::save(&self.folder, &self.settings) {
            Ok(()) => {
                self.saved = self.settings.clone();
                None
            }
            Err(error) => {
                log::write(&format!("Saving failed: {error}"));
                Some(format!("Your changes could not be saved: {error}"))
            }
        }
    }

    /// Makes the window higher, or lower again, and keeps it above the taskbar.
    fn grow(&mut self, ctx: &Context, more: f32) {
        let (inner, outer, scale, maximized) = ctx.input(|input| {
            let window = input.viewport();
            let scale = input.pixels_per_point();
            (input.content_rect().size(), window.outer_rect, scale, window.maximized)
        });
        self.grown = Some(0.0);
        let Some(outer) = outer.filter(|_| maximized != Some(true)) else { return };
        let pixels = [outer.left(), outer.top(), outer.right(), outer.bottom()];
        let Some(free) = windows::free_area(pixels.map(|side| (side * scale) as i32)) else {
            return;
        };
        let [_, top, _, bottom] = free.map(|side| side as f32 / scale);
        let frame = outer.height() - inner.y;
        let height = (inner.y + more).min(bottom - top - frame).max(ui::LEAST_SIZE[1]);
        self.grown = Some(height - inner.y);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(inner.x, height)));
        let highest = (bottom - height - frame).max(top);
        if outer.top() > highest {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(outer.left(), highest)));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive();
        self.around.status = self.controls.status();
        if self.around.status.is_some() {
            self.hush();
            self.view.add_pending(&mut self.settings);
            self.view.forget_removed();
        }
        // Someone who goes elsewhere doesn't want their next key to be taken.
        if self.around.status.is_some() || !ctx.input(|input| input.focused) {
            windows::choose_key(false);
        }
        let choosing = windows::is_choosing();
        if self.around.choosing_key && !choosing {
            self.hush();
        }
        self.around.choosing_key = choosing;
        if choosing {
            ctx.request_repaint_after(windows::choosing_left());
        }
        if self.grown.is_none() {
            self.grow(&ctx, if self.settings.more { ui::OPTIONS } else { 0.0 });
        }
        let act = self.view.show(ui, &mut self.settings, &self.around);
        let pending = self.view.pending();
        if self.settings != self.passed_on || pending != self.pending.as_deref() {
            if self.settings != self.passed_on {
                self.changed = Some(Instant::now());
            }
            self.passed_on = self.settings.clone();
            self.pending = pending.map(String::from);
            let mut next = self.settings.clone();
            next.texts.extend(self.pending.clone());
            self.controls.set(&next);
            self.hush();
        }
        match act {
            Some(Act::Start) => self.controls.start(),
            Some(Act::Stop) => self.controls.stop(),
            Some(Act::ChooseKey) => {
                windows::choose_key(true);
                ctx.request_repaint();
            }
            Some(Act::KeepKey) => {
                windows::choose_key(false);
                ctx.request_repaint();
            }
            Some(Act::Options(true)) => self.grow(&ctx, ui::OPTIONS),
            Some(Act::Options(false)) => {
                windows::choose_key(false);
                self.grow(&ctx, -self.grown.unwrap_or_default());
            }
            None => {}
        }
        if let Some(changed) = self.changed {
            match SAVE_AFTER.checked_sub(changed.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => {
                    if let Some(problem) = self.save() {
                        self.say(problem);
                    }
                }
            }
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.controls.close();
        if let Some(problem) = self.save() {
            windows::alert(&problem);
        }
    }
}
