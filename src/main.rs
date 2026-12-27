#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{Ui, ViewportBuilder, ViewportCommand, vec2};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use typework::{
    controls::{Controls, Outcome},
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
    /// What is on disk, and what the next run uses.
    saved: Settings,
    passed_on: Settings,
    /// When the settings last changed, if that isn't saved yet.
    changed: Option<Instant>,
    /// The file is there but can't be read, so it stays as it is.
    keep_file: bool,
    controls: Controls,
    events: Receiver<Event>,
    view: View,
    around: Around,
    /// Room for the options, if they were open the last time.
    first: Option<Act>,
}

impl App {
    fn new(ctx: &eframe::egui::Context) -> Self {
        let folder = store::folder();
        let mut around = Around::default();
        let mut keep_file = false;
        let settings = match store::load(&folder) {
            Ok((settings, damaged)) => {
                if damaged {
                    around.notice = Some(format!(
                        "Your saved texts could not be read, so the list is empty. The old file is still in {}",
                        folder.display()
                    ));
                }
                settings
            }
            Err(error) => {
                keep_file = true;
                around.notice = Some(format!(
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
            around.notice = Some(format!("The start and stop key doesn't work: {error}"));
        }
        Self {
            first: settings.more.then_some(Act::Grow(ui::OPTIONS)),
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
                    self.stop_choosing();
                }
                Event::Canceled => self.stop_choosing(),
                Event::Refused => {
                    let text = "You need that key for typing. Choose another one, such as F8.";
                    self.say(text.into());
                }
            }
        }
        match self.controls.outcome() {
            None | Some(Outcome::Ended(End::Stopped, _)) => {}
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

    fn stop_choosing(&mut self) {
        windows::choose_key(false);
        self.around.choosing_key = false;
        self.around.notice = None;
    }

    fn save(&mut self) {
        self.changed = None;
        if self.keep_file || self.settings == self.saved {
            return;
        }
        match store::save(&self.folder, &self.settings) {
            Ok(()) => self.saved = self.settings.clone(),
            Err(error) => self.say(format!("Your changes could not be saved: {error}")),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive();
        self.around.status = self.controls.status();
        if self.around.status.is_some() {
            self.around.notice = None;
            self.view.forget_removed();
        }
        // Someone who goes elsewhere doesn't want their next key to be taken.
        let leaves = self.around.status.is_some() || !ctx.input(|input| input.focused);
        if self.around.choosing_key && leaves {
            self.stop_choosing();
        }
        let act = self.view.show(ui, &mut self.settings, &self.around);
        match act.or(self.first.take()) {
            Some(Act::Start) => self.controls.start(),
            Some(Act::Stop) => self.controls.stop(),
            Some(Act::ChooseKey) => {
                windows::choose_key(true);
                self.around.choosing_key = true;
            }
            Some(Act::KeepKey) => self.stop_choosing(),
            Some(Act::Grow(more)) => {
                let (size, screen, maximized) = ctx.input(|input| {
                    let window = input.viewport();
                    (input.content_rect().size(), window.monitor_size, window.maximized)
                });
                // Leaves room for the title bar and the taskbar.
                let most = screen.map_or(f32::INFINITY, |screen| screen.y - 120.0);
                if maximized != Some(true) {
                    let height = (size.y + more).min(most.max(size.y)).max(ui::LEAST_SIZE[1]);
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(size.x, height)));
                }
            }
            None => {}
        }
        if self.settings != self.passed_on {
            self.passed_on = self.settings.clone();
            self.controls.set(&self.settings);
            self.changed = Some(Instant::now());
        }
        if let Some(changed) = self.changed {
            match SAVE_AFTER.checked_sub(changed.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => self.save(),
            }
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.controls.close();
        self.save();
    }
}
