//! Uses the window as a person with a keyboard or a screen reader does.

use eframe::egui::{Key, Pos2, Vec2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use typework::{
    model::{Order, Settings},
    run::{Shown, Status},
    ui::{self, Act, Around, View},
};

#[derive(Default)]
struct Test {
    view: View,
    settings: Settings,
    around: Around,
    acts: Vec<Act>,
}

fn open(texts: &[&str]) -> Harness<'static, Test> {
    let texts = texts.iter().map(|&text| text.into()).collect();
    let test = Test { settings: Settings { texts, ..Settings::default() }, ..Test::default() };
    let mut ready = false;
    let mut harness = Harness::builder().with_step_dt(0.03).build_ui_state(
        move |ui, test: &mut Test| {
            if ready {
                test.acts.extend(test.view.show(ui, &mut test.settings, &test.around));
            } else {
                ui::set_up(ui.ctx());
                ready = true;
            }
        },
        test,
    );
    harness.set_size(vec2(460.0, 900.0));
    harness.run_steps(4);
    harness
}

fn click(harness: &mut Harness<Test>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(4);
}

fn press(harness: &mut Harness<Test>, key: Key) {
    harness.key_press(key);
    harness.run_steps(4);
}

fn write(harness: &mut Harness<Test>, text: &str) {
    harness.event(eframe::egui::Event::Text(text.into()));
    harness.run_steps(4);
}

fn texts<'a>(harness: &'a Harness<Test>) -> Vec<&'a str> {
    harness.state().settings.texts.iter().map(String::as_str).collect()
}

#[test]
fn texts_are_added_with_enter_or_the_button() {
    let mut harness = open(&[]);
    click(&mut harness, "New text");
    write(&mut harness, "one");
    press(&mut harness, Key::Enter);
    // The field keeps the focus, so that the next one can be written at once.
    write(&mut harness, "two");
    click(&mut harness, "Add");
    press(&mut harness, Key::Enter);
    assert_eq!(texts(&harness), ["one", "two"]);
}

#[test]
fn a_text_is_changed_in_its_row() {
    let mut harness = open(&["one", "two"]);
    click(&mut harness, "Text 2");
    press(&mut harness, Key::End);
    write(&mut harness, "!");
    assert_eq!(texts(&harness), ["one", "two!"]);
}

#[test]
fn a_removed_text_comes_back_in_its_place() {
    let mut harness = open(&["one", "two", "three"]);
    click(&mut harness, "Remove text 2");
    assert_eq!(texts(&harness), ["one", "three"]);
    harness.run_steps(20);
    click(&mut harness, "Undo");
    assert_eq!(texts(&harness), ["one", "two", "three"]);
    assert!(harness.query_by_label("Undo").is_none());
}

#[test]
fn a_double_click_removes_one_text() {
    for number in 1..=4 {
        let mut harness = open(&["one", "two", "three", "four"]);
        harness.set_size(vec2(460.0, 640.0));
        harness.run_steps(4);
        let cross = harness.get_by_label(&format!("Remove text {number}")).rect().center();
        for _ in 0..2 {
            harness.drag_at(cross);
            harness.drop_at(cross);
            harness.run_steps(3);
        }
        assert_eq!(texts(&harness).len(), 3, "{number}");
        harness.run_steps(20);
        let undo = harness.get_by_label("Undo").rect().center();
        for _ in 0..2 {
            harness.drag_at(undo);
            harness.drop_at(undo);
            harness.run_steps(3);
        }
        assert_eq!(texts(&harness), ["one", "two", "three", "four"]);
    }
}

#[test]
fn every_removed_text_comes_back() {
    let mut harness = open(&["one", "two", "three"]);
    for _ in 0..3 {
        click(&mut harness, "Remove text 1");
        harness.run_steps(20);
    }
    for _ in 0..3 {
        click(&mut harness, "Undo");
        harness.run_steps(20);
    }
    assert_eq!(texts(&harness), ["one", "two", "three"]);
}

#[test]
fn removing_does_not_move_the_other_texts() {
    let mut harness = open(&["one", "two", "three"]);
    let before = harness.get_by_label("Text 1").rect();
    click(&mut harness, "Remove text 3");
    assert_eq!(harness.get_by_label("Text 1").rect(), before);
}

#[test]
fn the_keyboard_stays_where_a_text_was_removed() {
    let mut harness = open(&["one", "two", "three"]);
    harness.get_by_label("Remove text 2").focus();
    harness.run_steps(2);
    for next in ["Remove text 2", "Remove text 1", "New text"] {
        press(&mut harness, Key::Space);
        harness.run_steps(20);
        assert!(harness.get_by_label(next).is_focused(), "{next}");
    }
}

#[test]
fn what_has_the_keyboard_is_in_sight() {
    let many: Vec<String> = (0..30).map(|n| n.to_string()).collect();
    let mut harness = open(&many.iter().map(String::as_str).collect::<Vec<_>>());
    harness.set_size(vec2(460.0, 640.0));
    harness.state_mut().settings.more = true;
    harness.run_steps(4);
    let in_sight = |harness: &Harness<Test>, label: &str| {
        let area = harness.get_by_label(label).rect();
        let start = harness.get_by_label("Start, F12").rect().top();
        assert!(area.top() >= 0.0 && area.bottom() <= start, "{label}: {area:?}");
    };
    for label in ["Start and stop key: F12", "Text 25", "Remove text 3", "Remove text 28"] {
        harness.get_by_label(label).focus();
        harness.run_steps(30);
        in_sight(&harness, label);
    }
    harness.get_by_label(&format!("Move text 1: {MOVE}")).focus();
    harness.run_steps(30);
    for _ in 0..15 {
        press(&mut harness, Key::ArrowDown);
    }
    harness.run_steps(30);
    assert_eq!(texts(&harness)[15], "0");
    in_sight(&harness, &format!("Move text 16: {MOVE}"));
}

#[test]
fn everything_fits_in_the_smallest_window() {
    let mut harness = open(&["one"]);
    harness.set_size(ui::LEAST_SIZE.into());
    harness.state_mut().around.status = typing(&"word ".repeat(200), "");
    harness.state_mut().around.status.as_mut().unwrap().shown = Shown::Modifier;
    harness.run_steps(30);
    let sent = harness.get_by_label("0 texts typed").rect();
    assert!(sent.bottom() <= harness.get_by_label("Stop, F12").rect().top(), "{sent:?}");
}

const MOVE: &str = "drag, or press the up and down arrows";

#[test]
fn the_order_changes_with_the_arrow_keys() {
    let mut harness = open(&["one", "two", "three"]);
    harness.get_by_label(&format!("Move text 1: {MOVE}")).focus();
    harness.run_steps(2);
    for expected in [["two", "one", "three"], ["two", "three", "one"], ["two", "three", "one"]] {
        press(&mut harness, Key::ArrowDown);
        assert_eq!(texts(&harness), expected);
    }
    press(&mut harness, Key::ArrowUp);
    assert_eq!(texts(&harness), ["two", "one", "three"]);
}

#[test]
fn the_order_changes_by_dragging() {
    let mut harness = open(&["one", "two", "three", "four"]);
    let start = harness.get_by_label(&format!("Move text 1: {MOVE}")).rect().center();
    harness.drag_at(start);
    harness.run_steps(2);
    for step in 1..=11 {
        harness.hover_at(start + Vec2::DOWN * 10.0 * step as f32);
        harness.run_steps(2);
    }
    harness.drop_at(start + Vec2::DOWN * 110.0);
    harness.run_steps(4);
    assert_eq!(texts(&harness), ["two", "three", "one", "four"]);
}

#[test]
fn start_needs_a_text() {
    let mut harness = open(&[" "]);
    assert!(harness.get_by_label("Start, F12").accesskit_node().is_disabled());
    click(&mut harness, "Start, F12");
    assert!(harness.state().acts.is_empty());
    let mut harness = open(&["one"]);
    click(&mut harness, "Start, F12");
    assert_eq!(harness.state().acts, [Act::Start]);
}

#[test]
fn options_are_behind_a_button() {
    let mut harness = open(&["one"]);
    assert!(harness.query_by_label("Countdown in seconds").is_none());
    click(&mut harness, "Press Enter after each text");
    assert!(!harness.state().settings.enter);
    click(&mut harness, "More options");
    assert_eq!(harness.state().acts, [Act::Options(true)]);
    harness.get_by_label("Countdown in seconds");
    click(&mut harness, "Start and stop key: F12");
    assert_eq!(harness.state().acts.last(), Some(&Act::ChooseKey));
    harness.state_mut().around.choosing_key = true;
    harness.run_steps(2);
    click(&mut harness, "Start and stop key: Press a key");
    assert_eq!(harness.state().acts.last(), Some(&Act::KeepKey));
    harness.state_mut().around.choosing_key = false;
    harness.state_mut().settings.key = 0x77;
    harness.run_steps(2);
    harness.get_by_label("Start, F8");
    let order = field(&harness, "Order");
    harness.hover_at(order);
    harness.drag_at(order);
    harness.drop_at(order);
    harness.run_steps(4);
    click(&mut harness, "Random");
    assert_eq!(harness.state().settings.order, Order::Random);
}

/// The middle of the field with this label, which is to the right of the label itself.
fn field(harness: &Harness<Test>, label: &str) -> Pos2 {
    let places = harness.get_all_by_label(label).map(|node| node.rect().center());
    places.max_by(|a, b| a.x.total_cmp(&b.x)).unwrap()
}

#[test]
fn numbers_can_be_typed_and_zero_has_a_name() {
    let mut harness = open(&["one"]);
    harness.state_mut().settings.more = true;
    harness.run_steps(4);
    for (label, typed, expected) in [
        ("Countdown in seconds", "0", 0),
        ("Countdown in seconds", "off", 0),
        ("Countdown in seconds", "10", 10),
        ("Countdown in seconds", "999", 60),
    ] {
        let place = field(&harness, label);
        harness.hover_at(place);
        harness.drag_at(place);
        harness.drop_at(place);
        harness.run_steps(4);
        write(&mut harness, typed);
        press(&mut harness, Key::Enter);
        assert_eq!(harness.state().settings.countdown, expected, "{typed}");
    }
}

#[test]
fn a_run_shows_only_itself_and_stop() {
    let mut harness = open(&["one"]);
    harness.state_mut().around.status = Some(Status {
        shown: Shown::Typing,
        done: "o".into(),
        rest: "ne".into(),
        number: 1,
        of: 1,
        sent: 0,
    });
    harness.run_steps(20);
    assert!(harness.query_by_label("Add").is_none());
    click(&mut harness, "Stop, F12");
    assert_eq!(harness.state().acts, [Act::Stop]);
}

#[test]
fn a_double_click_on_start_does_not_stop() {
    let mut harness = open(&["one"]);
    let place = harness.get_by_label("Start, F12").rect().center();
    let click = |harness: &mut Harness<Test>| {
        harness.hover_at(place);
        harness.drag_at(place);
        harness.drop_at(place);
        harness.step();
    };
    click(&mut harness);
    let status = Status {
        shown: Shown::Countdown(3),
        done: String::new(),
        rest: "one".into(),
        number: 1,
        of: 1,
        sent: 0,
    };
    harness.state_mut().around.status = Some(status);
    click(&mut harness);
    assert_eq!(harness.state().acts, [Act::Start]);
    harness.run_steps(60);
    click(&mut harness);
    assert_eq!(harness.state().acts, [Act::Start, Act::Stop]);
}

#[test]
fn a_text_that_is_not_added_counts() {
    let mut harness = open(&[]);
    click(&mut harness, "New text");
    write(&mut harness, "hello");
    assert_eq!(harness.state().view.pending(), Some("hello"));
    click(&mut harness, "Start, F12");
    assert_eq!(harness.state().acts, [Act::Start]);
    let test = harness.state_mut();
    test.view.add_pending(&mut test.settings);
    assert_eq!((texts(&harness), harness.state().view.pending()), (vec!["hello"], None));
}

fn typing(done: &str, rest: &str) -> Option<Status> {
    let (done, rest) = (done.into(), rest.into());
    Some(Status { shown: Shown::Typing, done, rest, number: 1, of: 1, sent: 0 })
}

#[test]
fn a_long_text_scrolls_along_while_it_is_typed() {
    let mut harness = open(&["one"]);
    let words = "word ".repeat(200);
    for (done, rest) in [(&words[..], ""), ("", &words[..])] {
        harness.state_mut().around.status = typing(done, rest);
        harness.run_steps(30);
        let text = harness.get_by_label(&words).rect();
        let below = harness.get_by_label("0 texts typed").rect().top();
        let end_is_in_sight = text.bottom() < below;
        assert_eq!(end_is_in_sight, rest.is_empty(), "{text:?} {below}");
    }
}

#[test]
fn a_screen_reader_hears_messages_and_pauses() {
    let mut harness = open(&["one"]);
    harness.state_mut().around.notice = Some("Finished: 1 text typed.".into());
    harness.run_steps(3);
    let live = |harness: &Harness<Test>, label: &str| {
        harness.get_by_label(label).accesskit_node().live() != eframe::egui::accesskit::Live::Off
    };
    assert!(live(&harness, "Finished: 1 text typed."));
    harness.state_mut().around.status = typing("o", "ne");
    harness.run_steps(3);
    assert!(live(&harness, "Text 1 of 1"));
}

#[test]
fn the_keyboard_can_start_and_stop() {
    let mut harness = open(&["one"]);
    harness.get_by_label("Start, F12").focus();
    harness.run_steps(2);
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().acts, [Act::Start]);
    harness.state_mut().around.status = typing("", "one");
    harness.run_steps(30);
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().acts, [Act::Start, Act::Stop]);
    harness.state_mut().around.status = None;
    harness.run_steps(30);
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().acts, [Act::Start, Act::Stop, Act::Start]);
}

#[test]
fn start_stays_in_sight_in_a_low_window() {
    let many: Vec<String> = (0..60).map(|n| n.to_string()).collect();
    let mut harness = open(&many.iter().map(String::as_str).collect::<Vec<_>>());
    harness.state_mut().settings.more = true;
    for height in [420.0, 640.0, 1000.0] {
        harness.set_size(vec2(400.0, height));
        harness.run_steps(6);
        let start = harness.get_by_label("Start, F12").rect();
        assert!(start.bottom() <= height && start.height() >= 60.0, "{height}: {start:?}");
    }
}
