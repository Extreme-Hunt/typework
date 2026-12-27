//! A run, from the countdown to the end. It decides what has to happen and doesn't touch Windows,
//! so that tests can give it any time and any window.

use crate::model::{Order, Settings, is_text};
use std::time::{Duration, Instant};

/// How long a window has to be left alone in front before a run takes it. Someone who clicks a window may
/// still be clicking the right box in it.
const SETTLE: Duration = Duration::from_millis(600);
/// The same before the first letter in the chosen window. A window that comes to the front needs a moment
/// before it gives the letters to the right box.
const RESUME: Duration = Duration::from_millis(300);
/// How often to look whether something changed.
const LOOK: Duration = Duration::from_millis(20);

/// The window that would get the letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    /// Typework, the taskbar, the desktop, or nothing at all.
    Nothing,
    Window(isize),
    /// It runs as administrator, and Windows keeps our letters from it.
    Admin(isize),
}

/// The world around a run, at one moment.
#[derive(Clone, Copy, Debug)]
pub struct World {
    pub front: Front,
    /// Whether the chosen window still exists.
    pub target_exists: bool,
    /// Ctrl, Alt, Shift or the Windows key, which would turn a letter into a shortcut.
    pub modifier: bool,
    pub mouse_button: bool,
    /// Whether someone used the mouse, the keyboard or the screen in the last second.
    pub input: bool,
    /// Whether the window that was in front has just been minimized or closed, so that Windows chose another.
    pub gone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Letter(char),
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// By the user.
    Stopped,
    /// After the number of texts that was asked for.
    Finished,
    WindowClosed,
    Admin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Send this, and then call `sent`, unless Windows refused it.
    Send(Stroke),
    Wait(Duration),
    End(End),
}

/// What the window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Seconds left.
    Countdown(u64),
    Choose,
    Typing,
    /// Seconds until the next text.
    Waiting(u64),
    OtherWindow,
    Modifier,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub shown: Shown,
    /// The text that is being typed or comes next, split in what is done and what isn't.
    pub done: String,
    pub rest: String,
    pub number: usize,
    pub of: usize,
    pub sent: u32,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Countdown { until: Instant },
    Choosing,
    Typing { due: Instant },
    Waiting { until: Instant },
}

pub struct Run {
    texts: Vec<Vec<char>>,
    settings: Settings,
    phase: Phase,
    shown: Shown,
    target: Option<isize>,
    /// What is in front, and since when it is left alone there.
    front: Option<(Front, Instant)>,
    /// The window that someone started the run in, switched to or clicked. Another one can come to the front
    /// by itself, or because Typework is minimized.
    chosen: Option<Front>,
    text: usize,
    /// How many letters of this text are done.
    position: usize,
    sent: u32,
    random: u64,
}

impl Run {
    /// `None` without a text. Any `seed` is fine.
    pub fn new(settings: &Settings, seed: u64, now: Instant) -> Option<Self> {
        let texts: Vec<Vec<char>> = settings
            .texts
            .iter()
            .filter(|text| is_text(text))
            .map(|text| text.chars().filter(|c| !c.is_control()).collect())
            .collect();
        if texts.is_empty() {
            return None;
        }
        let countdown = u64::from(settings.countdown);
        let mut run = Self {
            texts,
            settings: settings.clone(),
            phase: Phase::Countdown { until: now + Duration::from_secs(countdown) },
            shown: if countdown > 0 { Shown::Countdown(countdown) } else { Shown::Choose },
            target: None,
            front: None,
            chosen: None,
            text: 0,
            position: 0,
            sent: 0,
            random: seed | 1,
        };
        if settings.order == Order::Random {
            run.text = run.below(run.texts.len());
        }
        Some(run)
    }

    pub fn target(&self) -> Option<isize> {
        self.target
    }

    pub fn status(&self) -> Status {
        let (done, rest) = self.texts[self.text].split_at(self.position.min(self.letters()));
        Status {
            shown: self.shown.clone(),
            done: done.iter().collect(),
            rest: rest.iter().collect(),
            number: self.text + 1,
            of: self.texts.len(),
            sent: self.sent,
        }
    }

    pub fn next(&mut self, now: Instant, world: World) -> Next {
        if self.target.is_some() && !world.target_exists {
            return Next::End(End::WindowClosed);
        }
        let touched = world.modifier || world.mouse_button;
        let since = match self.front {
            // What was in front already when the run started is ready.
            None if !touched => now.checked_sub(RESUME).unwrap_or(now),
            Some((front, since)) if front == world.front && !touched => since,
            _ => now,
        };
        let by_someone = match self.front {
            None => true,
            Some((front, _)) if front == world.front => world.mouse_button,
            Some(_) => world.input && !world.gone,
        };
        if by_someone && world.front != Front::Nothing {
            self.chosen = Some(world.front);
        }
        // That ends the run, so it can't do harm, and it tells why nothing is typed.
        let ready = self.chosen == Some(world.front) || matches!(world.front, Front::Admin(_));
        self.front = Some((world.front, since));
        let alone = now.duration_since(since);
        match self.phase {
            Phase::Countdown { until } => {
                if let Some(left) = left(until, now) {
                    self.shown = Shown::Countdown(seconds(left));
                    return Next::Wait(left.min(LOOK));
                }
                if ready {
                    return self.take(world.front, now, alone, world);
                }
                self.shown = Shown::Choose;
                self.phase = Phase::Choosing;
                Next::Wait(LOOK)
            }
            Phase::Choosing if ready && alone >= SETTLE => {
                self.take(world.front, now, alone, world)
            }
            Phase::Choosing => {
                self.shown = Shown::Choose;
                Next::Wait(LOOK)
            }
            Phase::Typing { due } => self.typing(due, now, alone, world),
            Phase::Waiting { until } => match left(until, now) {
                Some(left) => {
                    self.shown = Shown::Waiting(seconds(left));
                    Next::Wait(left.min(LOOK))
                }
                None => {
                    self.phase = Phase::Typing { due: now };
                    self.typing(now, now, alone, world)
                }
            },
        }
    }

    fn take(&mut self, front: Front, now: Instant, alone: Duration, world: World) -> Next {
        match front {
            Front::Window(window) => {
                self.target = Some(window);
                self.phase = Phase::Typing { due: now };
                self.typing(now, now, alone, world)
            }
            Front::Admin(_) => Next::End(End::Admin),
            Front::Nothing => Next::Wait(LOOK),
        }
    }

    fn typing(&mut self, due: Instant, now: Instant, alone: Duration, world: World) -> Next {
        let other_window = self.target.map(Front::Window) != Some(world.front);
        // A click may be on its way to another window, or to another place in this one.
        if other_window || alone < RESUME {
            if other_window {
                self.shown = Shown::OtherWindow;
            } else if world.modifier {
                self.shown = Shown::Modifier;
            }
            // Goes on at the usual pace afterwards, without making up for this.
            self.phase = Phase::Typing { due: now };
            return Next::Wait(LOOK);
        }
        self.shown = Shown::Typing;
        if let Some(left) = left(due, now) {
            return Next::Wait(left.min(LOOK));
        }
        Next::Send(match self.texts[self.text].get(self.position) {
            Some(&letter) => Stroke::Letter(letter),
            None => Stroke::Enter,
        })
    }

    /// The last stroke has arrived.
    pub fn sent(&mut self, now: Instant) -> Option<End> {
        self.position += 1;
        if self.position < self.letters() + usize::from(self.settings.enter) {
            let pause = Duration::from_secs(1) / self.settings.speed;
            let due = match self.phase {
                Phase::Typing { due } => due,
                _ => now,
            };
            // Makes up for a wait that took a little longer.
            let next = (due + pause).max(now.checked_sub(pause).unwrap_or(now));
            self.phase = Phase::Typing { due: next };
            return None;
        }
        self.sent += 1;
        if self.settings.stop_after > 0 && self.sent >= self.settings.stop_after {
            return Some(End::Finished);
        }
        self.position = 0;
        self.text = self.following();
        let wait = u64::from(self.settings.every);
        self.phase = Phase::Waiting { until: now + Duration::from_secs(wait) };
        self.shown = Shown::Waiting(wait);
        None
    }

    fn letters(&self) -> usize {
        self.texts[self.text].len()
    }

    fn following(&mut self) -> usize {
        let count = self.texts.len();
        match self.settings.order {
            // Any of the others, so never the same one twice in a row.
            Order::Random if count > 1 => (self.text + 1 + self.below(count - 1)) % count,
            _ => (self.text + 1) % count,
        }
    }

    /// A random number below `count` (xorshift).
    fn below(&mut self, count: usize) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        ((self.random >> 16) % count as u64) as usize
    }
}

fn left(until: Instant, now: Instant) -> Option<Duration> {
    until.checked_duration_since(now).filter(|left| !left.is_zero())
}

/// Rounded up, so that a countdown of 3 starts with 3.
fn seconds(left: Duration) -> u64 {
    left.as_millis().div_ceil(1000) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: Front = Front::Window(7);

    fn at(front: Front) -> World {
        World {
            front,
            target_exists: true,
            modifier: false,
            mouse_button: false,
            input: true,
            gone: false,
        }
    }

    fn clicked(front: Front) -> World {
        World { mouse_button: true, ..at(front) }
    }

    struct Test {
        run: Run,
        start: Instant,
        now: Instant,
        typed: String,
    }

    impl Test {
        fn new(settings: Settings) -> Self {
            let now = Instant::now();
            let run = Run::new(&settings, 42, now).unwrap();
            Self { run, start: now, now, typed: String::new() }
        }

        /// Lets time pass, and returns how the run ended if it did.
        fn pass(&mut self, time: Duration, world: World) -> Option<End> {
            let until = self.now + time;
            while self.now < until {
                match self.run.next(self.now, world) {
                    Next::Send(stroke) => {
                        self.typed.push(match stroke {
                            Stroke::Letter(letter) => letter,
                            Stroke::Enter => '\n',
                        });
                        if let Some(end) = self.run.sent(self.now) {
                            return Some(end);
                        }
                    }
                    Next::Wait(time) => {
                        assert!(!time.is_zero() && time <= LOOK);
                        self.now += time;
                    }
                    Next::End(end) => return Some(end),
                }
            }
            None
        }

        fn shown(&self) -> Shown {
            self.run.status().shown
        }
    }

    fn settings(texts: &[&str]) -> Settings {
        Settings { texts: texts.iter().map(|&text| text.into()).collect(), ..Settings::default() }
    }

    fn secs(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    #[test]
    fn types_in_turn_and_starts_over() {
        let mut test =
            Test::new(Settings { stop_after: 4, ..settings(&["één", " ", "b😀", ""]) });
        assert_eq!(test.pass(secs(100.0), at(APP)), Some(End::Finished));
        assert_eq!(test.typed, "één\nb😀\néén\nb😀\n");
        // 3 to count down, 3 waits of 5, and the letters at 20 a second.
        let took = (test.now - test.start).as_secs_f64();
        assert!((18.4..18.6).contains(&took), "{took}");
    }

    #[test]
    fn enter_can_be_off() {
        let mut test = Test::new(Settings { enter: false, stop_after: 2, ..settings(&["ab"]) });
        assert_eq!(test.pass(secs(100.0), at(APP)), Some(End::Finished));
        assert_eq!(test.typed, "abab");
    }

    #[test]
    fn a_text_cannot_press_other_keys() {
        let mut test = Test::new(Settings { stop_after: 1, ..settings(&["a\n\tb\u{8}"]) });
        test.pass(secs(100.0), at(APP));
        assert_eq!(test.typed, "ab\n");
    }

    #[test]
    fn counts_down_first() {
        let mut test = Test::new(settings(&["a"]));
        assert_eq!(test.shown(), Shown::Countdown(3));
        test.pass(secs(2.5), at(APP));
        assert_eq!((test.shown(), test.typed.as_str()), (Shown::Countdown(1), ""));
        test.pass(secs(1.0), at(APP));
        assert_eq!(test.typed, "a\n");
        assert_eq!(test.shown(), Shown::Waiting(5));
    }

    #[test]
    fn without_a_countdown_the_window_in_front_is_used_at_once() {
        let mut test = Test::new(Settings { countdown: 0, ..settings(&["a"]) });
        assert_eq!(test.run.next(test.now, at(APP)), Next::Send(Stroke::Letter('a')));
        for held in [World { modifier: true, ..at(APP) }, World { mouse_button: true, ..at(APP) }] {
            let mut test = Test::new(Settings { countdown: 0, ..settings(&["a"]) });
            assert_eq!(test.run.next(test.now, held), Next::Wait(LOOK));
        }
    }

    #[test]
    fn waits_for_another_window_and_lets_it_settle() {
        let mut test = Test::new(Settings { countdown: 0, ..settings(&["a"]) });
        test.pass(secs(9.0), at(Front::Nothing));
        assert_eq!(test.shown(), Shown::Choose);
        test.pass(secs(5.0), World { mouse_button: true, ..at(APP) });
        test.pass(secs(0.4), at(Front::Window(8)));
        test.pass(secs(0.02), clicked(APP));
        test.pass(secs(0.5), at(APP));
        assert_eq!((test.shown(), test.typed.as_str()), (Shown::Choose, ""));
        test.pass(secs(0.5), at(APP));
        assert_eq!((test.run.target(), test.typed.as_str()), (Some(7), "a\n"));
    }

    #[test]
    fn pauses_in_the_middle_for_another_window_or_a_held_key() {
        let mut test = Test::new(Settings { countdown: 0, ..settings(&["abcdefgh"]) });
        test.pass(secs(0.12), at(APP));
        assert_eq!(test.typed, "abc");
        for (world, shown) in [
            (at(Front::Window(8)), Shown::OtherWindow),
            (at(Front::Nothing), Shown::OtherWindow),
            (at(Front::Admin(9)), Shown::OtherWindow),
            (World { modifier: true, ..at(APP) }, Shown::Modifier),
            (World { mouse_button: true, ..at(APP) }, Shown::Modifier),
        ] {
            assert_eq!(test.pass(secs(30.0), world), None);
            assert_eq!((test.shown(), test.typed.as_str()), (shown, "abc"));
        }
        test.pass(secs(0.25), at(APP));
        assert_eq!(test.typed, "abc", "the window gets a moment");
        test.pass(secs(0.05), at(APP));
        // No burst to make up for the pause.
        test.pass(secs(0.06), at(APP));
        assert!((4..=6).contains(&test.typed.len()), "{}", test.typed);
        test.pass(secs(1.0), at(APP));
        assert_eq!(test.typed, "abcdefgh\n");
    }

    #[test]
    fn a_window_that_was_just_clicked_gets_a_moment() {
        // At the end of the countdown, and at the end of the wait between two texts.
        let mut test = Test::new(Settings { enter: false, ..settings(&["a"]) });
        for typed in ["a", "aa"] {
            let before = test.typed.clone();
            let wait = if before.is_empty() { 2.96 } else { 4.96 };
            test.pass(secs(wait), at(Front::Nothing));
            test.pass(secs(0.02), clicked(APP));
            test.pass(secs(0.25), at(APP));
            assert_eq!(test.typed, before, "too early");
            test.pass(secs(0.1), at(APP));
            assert_eq!(test.typed, typed);
        }
    }

    #[test]
    fn a_window_that_nobody_chose_gets_nothing() {
        let sudden = World { gone: true, ..at(APP) };
        let by_itself = World { input: false, ..at(APP) };
        for countdown in [0, 2] {
            for comes in [sudden, by_itself] {
                let mut test = Test::new(Settings { countdown, ..settings(&["a"]) });
                test.pass(secs(1.0), at(Front::Nothing));
                test.pass(secs(0.5), comes);
                test.pass(secs(30.0), at(APP));
                assert_eq!((test.shown(), test.typed.as_str()), (Shown::Choose, ""));
                test.pass(secs(0.02), clicked(APP));
                test.pass(secs(1.0), at(APP));
                assert_eq!((test.run.target(), test.typed.as_str()), (Some(7), "a\n"));
            }
        }
    }

    #[test]
    fn a_window_can_be_chosen_without_a_click_in_it() {
        // With the taskbar, Alt+Tab, the Windows key and a number, or a tap that was over already.
        for countdown in [0, 2] {
            let mut test = Test::new(Settings { countdown, ..settings(&["a"]) });
            test.pass(secs(0.5), at(Front::Nothing));
            test.pass(secs(0.1), clicked(Front::Nothing));
            test.pass(secs(0.1), at(Front::Nothing));
            test.pass(secs(3.0), at(APP));
            assert_eq!(test.typed, "a\n");
        }
    }

    #[test]
    fn a_popup_does_not_cancel_the_choice() {
        let mut test = Test::new(settings(&["a"]));
        test.pass(secs(1.0), at(APP));
        test.pass(secs(0.5), World { input: false, ..at(Front::Window(8)) });
        test.pass(secs(4.0), World { input: false, gone: true, ..at(APP) });
        assert_eq!((test.run.target(), test.typed.as_str()), (Some(7), "a\n"));
    }

    #[test]
    fn a_refused_letter_is_tried_again() {
        let mut test = Test::new(Settings { countdown: 0, ..settings(&["ab"]) });
        for _ in 0..3 {
            assert_eq!(test.run.next(test.now, at(APP)), Next::Send(Stroke::Letter('a')));
        }
    }

    #[test]
    fn ends_when_the_window_is_gone_or_out_of_reach() {
        let mut test = Test::new(Settings { countdown: 0, ..settings(&["a"]) });
        test.pass(secs(1.0), at(APP));
        let gone = World { target_exists: false, ..at(Front::Nothing) };
        assert_eq!(test.pass(secs(1.0), gone), Some(End::WindowClosed));
        let mut test = Test::new(settings(&["a"]));
        assert_eq!(test.pass(secs(9.0), at(Front::Admin(7))), Some(End::Admin));
        assert_eq!(test.typed, "");
    }

    #[test]
    fn random_uses_all_and_never_repeats() {
        let texts = ["a", "b", "c", "d"];
        let random =
            Settings { order: Order::Random, stop_after: 200, every: 1, ..settings(&texts) };
        let mut test = Test::new(Settings { enter: false, ..random.clone() });
        assert_eq!(test.pass(secs(1000.0), at(APP)), Some(End::Finished));
        let typed: Vec<char> = test.typed.chars().collect();
        assert!(typed.windows(2).all(|pair| pair[0] != pair[1]), "{}", test.typed);
        for letter in 'a'..='d' {
            assert!(typed.iter().filter(|&&c| c == letter).count() > 25, "{}", test.typed);
        }
        let mut one = Test::new(Settings { texts: vec!["a".into()], stop_after: 3, ..random });
        assert_eq!(one.pass(secs(1000.0), at(APP)), Some(End::Finished));
    }

    #[test]
    fn needs_a_text() {
        assert!(Run::new(&settings(&["", "  ", "\u{1}"]), 1, Instant::now()).is_none());
    }
}
