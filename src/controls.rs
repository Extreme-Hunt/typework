//! Starts and stops a run, from the window and from the thread that hears the key. The window can't do
//! that for the key, because it doesn't draw while it is minimized.

use crate::{
    log,
    model::Settings,
    run::{End, Next, Run, Status},
    windows::{self, Eyes},
};
use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::{JoinHandle, sleep},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// How a run ended, or why it didn't start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ended(End, u32),
    NoText,
    Crashed,
}

/// Someone who presses the key this soon after a run ended by itself wanted to stop it.
const JUST_ENDED: Duration = Duration::from_millis(500);

#[derive(Default)]
struct Inner {
    settings: Settings,
    status: Option<Status>,
    outcome: Option<Outcome>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// When a run last ended by itself.
    ended: Option<Instant>,
}

#[derive(Clone)]
pub struct Controls {
    inner: Arc<Mutex<Inner>>,
    /// Asks the window to draw again.
    changed: Arc<dyn Fn() + Send + Sync>,
}

impl Controls {
    pub fn new(settings: Settings, changed: impl Fn() + Send + Sync + 'static) -> Self {
        let inner = Inner { settings, ..Inner::default() };
        Self { inner: Arc::new(Mutex::new(inner)), changed: Arc::new(changed) }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the next run uses.
    pub fn set(&self, settings: &Settings) {
        self.lock().settings = settings.clone();
    }

    /// `None` when nothing runs.
    pub fn status(&self) -> Option<Status> {
        self.lock().status.clone()
    }

    /// Something to tell the user, once.
    pub fn outcome(&self) -> Option<Outcome> {
        self.lock().outcome.take()
    }

    /// For the start and stop key.
    pub fn toggle(&self) {
        let inner = self.lock();
        let running = inner.status.is_some();
        let just_ended = inner.ended.is_some_and(|ended| ended.elapsed() < JUST_ENDED);
        drop(inner);
        if running {
            self.stop();
        } else if !just_ended {
            self.start();
        }
    }

    pub fn stop(&self) {
        self.lock().stop.store(true, Relaxed);
    }

    pub fn start(&self) {
        let mut inner = self.lock();
        if inner.status.is_some() {
            return;
        }
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |time| time.as_nanos());
        if let Some(run) = Run::new(&inner.settings, seed as u64, Instant::now()) {
            log::write("A run starts");
            inner.status = Some(run.status());
            inner.outcome = None;
            inner.stop = Arc::default();
            windows::set_running(true);
            let (stop, controls) = (inner.stop.clone(), self.clone());
            inner.thread = Some(std::thread::spawn(move || {
                let mut over = Over(controls.clone(), Outcome::Crashed);
                over.1 = controls.work(run, &stop);
            }));
        } else {
            inner.outcome = Some(Outcome::NoText);
        }
        drop(inner);
        (self.changed)();
    }

    /// Stops, and waits until it has. For closing the program.
    pub fn close(&self) {
        self.stop();
        let thread = self.lock().thread.take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }

    fn work(&self, mut run: Run, stop: &AtomicBool) -> Outcome {
        let mut eyes = Eyes::default();
        // Forgets the clicks from before the run.
        eyes.look(None);
        let mut shown = run.status();
        let end = loop {
            if stop.load(Relaxed) {
                break End::Stopped;
            }
            let now = Instant::now();
            match run.next(now, eyes.look(run.target())) {
                Next::Send(stroke) => {
                    if !windows::send(stroke) {
                        sleep(Duration::from_millis(100));
                    } else if let Some(end) = run.sent(now) {
                        break end;
                    }
                }
                Next::Wait(time) => sleep(time),
                Next::End(end) => break end,
            }
            let status = run.status();
            if status != shown {
                shown = status.clone();
                self.lock().status = Some(status);
                (self.changed)();
            }
        };
        Outcome::Ended(end, run.status().sent)
    }
}

/// Tells how the run ended, also when it crashes, so that the window doesn't keep showing it.
struct Over(Controls, Outcome);

impl Drop for Over {
    fn drop(&mut self) {
        windows::set_running(false);
        log::write(&format!("It is over: {:?}", self.1));
        let mut inner = self.0.lock();
        inner.status = None;
        inner.outcome = Some(self.1);
        let stopped = matches!(self.1, Outcome::Ended(End::Stopped, _));
        inner.ended = (!stopped).then(Instant::now);
        drop(inner);
        (self.0.changed)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_is_told() {
        let controls = Controls::new(Settings::default(), || {});
        let over = Over(controls.clone(), Outcome::Crashed);
        let crash = std::thread::spawn(move || {
            let _over = over;
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(crash.join().is_err());
        assert_eq!((controls.status(), controls.outcome()), (None, Some(Outcome::Crashed)));
    }

    #[test]
    fn a_key_for_a_run_that_just_ended_starts_nothing() {
        let settings = Settings { texts: vec!["a".into()], countdown: 60, ..Settings::default() };
        let controls = Controls::new(settings, || {});
        drop(Over(controls.clone(), Outcome::Ended(End::WindowClosed, 1)));
        controls.toggle();
        let started = controls.status().is_some();
        controls.close();
        assert!(!started);
        sleep(JUST_ENDED);
        controls.toggle();
        assert!(controls.status().is_some());
        controls.close();
    }

    /// Never types: it stops during the countdown.
    #[test]
    fn starts_and_stops() {
        let controls = Controls::new(Settings::default(), || {});
        controls.toggle();
        assert_eq!((controls.status(), controls.outcome()), (None, Some(Outcome::NoText)));
        controls.set(&Settings { texts: vec!["a".into()], countdown: 60, ..Settings::default() });
        for _ in 0..2 {
            controls.toggle();
            assert!(controls.status().is_some());
            controls.toggle();
            controls.close();
            assert_eq!(controls.status(), None);
            assert_eq!(controls.outcome(), Some(Outcome::Ended(End::Stopped, 0)));
        }
    }
}
