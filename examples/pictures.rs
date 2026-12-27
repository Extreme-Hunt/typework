//! Takes a picture of every state of the window: `cargo run --example pictures -- <folder>`.
//! The window stays off the screen. Each picture is the width and height (u32) and then RGBA.

use eframe::egui::{self, Theme, Ui, ViewportBuilder, vec2};
use std::{path::PathBuf, sync::mpsc, time::Duration};
use typework::{
    model::Settings,
    run::{Shown, Status},
    ui::{self, Around, View},
};

type State = (&'static str, f32, Settings, Around);

fn states() -> Vec<State> {
    let texts = |texts: &[&str]| Settings {
        texts: texts.iter().map(|&text| text.into()).collect(),
        ..Settings::default()
    };
    let three = texts(&[
        "Good morning! The build is green.",
        "Tested on Windows 11, no problems found.",
        "Thanks, I will look at it today.",
    ]);
    let many = Settings {
        texts: (1..=50).map(|n| format!("Text number {n} 😀 日本語")).collect(),
        ..Settings::default()
    };
    let run = |shown, done: &str, rest: &str| Around {
        status: Some(Status {
            shown,
            done: done.into(),
            rest: rest.into(),
            number: 1,
            of: 3,
            sent: 3,
        }),
        ..Around::default()
    };
    let more = |settings: &Settings| Settings { more: true, ..settings.clone() };
    let say = |text: &str| Around { notice: Some(text.into()), ..Around::default() };
    let long = "A long text that goes on. ".repeat(20);
    vec![
        ("list", 640.0, three.clone(), Around::default()),
        ("empty", 640.0, Settings::default(), say("Write a text first.")),
        ("many", 640.0, many.clone(), Around::default()),
        ("more", 900.0, more(&three), Around::default()),
        (
            "key",
            900.0,
            Settings { countdown: 0, stop_after: 12, ..more(&three) },
            Around {
                choosing_key: true,
                ..say("You need that key for typing. Choose another one, such as F8.")
            },
        ),
        ("low", 640.0, more(&many), Around::default()),
        ("countdown", 640.0, three.clone(), run(Shown::Countdown(3), "", "Good morning!")),
        (
            "typing",
            640.0,
            three.clone(),
            run(Shown::Typing, "Good morn", "ing! The build is green."),
        ),
        ("waiting", 640.0, three.clone(), run(Shown::Waiting(4), "", &long)),
        ("paused", 420.0, three, run(Shown::Modifier, "Good morn", "ing! The build is green.")),
    ]
}

struct Pictures {
    folder: PathBuf,
    todo: Vec<(State, Theme)>,
    view: View,
    frames: u32,
    ready: Option<mpsc::Receiver<()>>,
}

impl eframe::App for Pictures {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(Duration::from_millis(10));
        if self.ready.as_ref().is_some_and(|ready| ready.try_recv().is_ok()) {
            self.ready = None;
            self.todo.pop();
            self.view = View::default();
            self.frames = 0;
        }
        let Some(((name, height, settings, around), theme)) = self.todo.last_mut() else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        ctx.set_theme(*theme);
        self.view.show(ui, settings, around);
        if self.frames == 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(ui::SIZE[0], *height)));
        }
        self.frames += 1;
        if self.frames == 12 {
            let (sender, ready) = mpsc::channel();
            self.ready = Some(ready);
            let file = self.folder.join(format!("{name}-{theme:?}.rgba"));
            ctx.request_screenshot(move |image| {
                let [width, height] = image.resolution().map(|side| side as u32);
                let mut bytes = [width.to_le_bytes(), height.to_le_bytes()].concat();
                bytes.extend(image.pixels().iter().flat_map(|pixel| pixel.to_array()));
                std::fs::write(file, bytes).unwrap();
                sender.send(()).unwrap();
            });
        }
    }
}

fn main() -> eframe::Result {
    let folder = PathBuf::from(std::env::args_os().nth(1).expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).unwrap();
    let viewport = ViewportBuilder::default()
        .with_inner_size(ui::SIZE)
        .with_position([-6000.0, 0.0])
        .with_active(false)
        .with_taskbar(false);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let todo = [Theme::Dark, Theme::Light]
        .into_iter()
        .flat_map(|theme| states().into_iter().map(move |state| (state, theme)))
        .collect();
    eframe::run_native(
        "Typework pictures",
        options,
        Box::new(|creation| {
            ui::set_up(&creation.egui_ctx);
            let view = View::default();
            Ok(Box::new(Pictures { folder, todo, view, frames: 0, ready: None }))
        }),
    )
}
