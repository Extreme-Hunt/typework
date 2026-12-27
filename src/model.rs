//! What the user sets, and the limits of it.

use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

pub const EVERY: RangeInclusive<u32> = 1..=86_400;
pub const SPEED: RangeInclusive<u32> = 1..=200;
/// 0 turns it off.
pub const COUNTDOWN: RangeInclusive<u32> = 0..=60;
/// 0 is never.
pub const STOP_AFTER: RangeInclusive<u32> = 0..=99_999;

const F12: u16 = 0x7B;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    #[default]
    TopToBottom,
    Random,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub texts: Vec<String>,
    /// Seconds between two texts.
    pub every: u32,
    /// Press Enter after each text.
    pub enter: bool,
    pub order: Order,
    pub stop_after: u32,
    /// Letters per second.
    pub speed: u32,
    /// Seconds before the first text.
    pub countdown: u32,
    /// The key that starts and stops, as a virtual key code of Windows.
    pub key: u16,
    /// Whether "More options" is open.
    pub more: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            texts: vec![],
            every: 5,
            enter: true,
            order: Order::default(),
            stop_after: 0,
            speed: 20,
            countdown: 3,
            key: F12,
            more: false,
        }
    }
}

impl Settings {
    /// Someone can edit the file by hand.
    pub fn within_limits(mut self) -> Self {
        let limit = |value: &mut u32, range: RangeInclusive<u32>| {
            *value = (*value).clamp(*range.start(), *range.end());
        };
        limit(&mut self.every, EVERY);
        limit(&mut self.speed, SPEED);
        limit(&mut self.countdown, COUNTDOWN);
        limit(&mut self.stop_after, STOP_AFTER);
        if !can_start(self.key) {
            self.key = F12;
        }
        self
    }

    pub fn has_text(&self) -> bool {
        self.texts.iter().any(|text| is_text(text))
    }
}

/// Whether there is something in it to type. Control characters are never typed.
pub fn is_text(text: &str) -> bool {
    text.chars().any(|c| !c.is_control() && !c.is_whitespace())
}

/// Whether nobody needs this key to write or to edit a text, because other programs don't get it.
pub fn can_start(key: u16) -> bool {
    matches!(key,
        0x13 // Pause
        | 0x2C | 0x2D // Print Screen, Insert
        | 0x70..=0x87 // F1 to F24
        | 0x91 // Scroll Lock
        | 0xA6..=0xB7 // browser, sound and media
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_from_a_file_are_kept_within_the_limits() {
        let wild = Settings {
            every: 0,
            speed: 9999,
            countdown: 9999,
            stop_after: u32::MAX,
            key: 0x41,
            ..Settings::default()
        };
        let tame = wild.within_limits();
        assert_eq!((tame.every, tame.speed, tame.countdown), (1, 200, 60));
        assert_eq!((tame.stop_after, tame.key), (99_999, F12));
        assert_eq!(Settings::default().within_limits(), Settings::default());
    }

    #[test]
    fn keys_for_typing_cannot_start() {
        // Backspace, Tab, Enter, Shift, Ctrl, Alt, Esc, Space, arrows, Delete, 0, A, Windows, 0 and + on
        // the numpad, comma.
        for key in
            [8, 9, 13, 16, 17, 18, 27, 32, 0x25, 0x28, 0x2E, 0x30, 0x41, 0x5B, 0x60, 0x6B, 0xBC]
        {
            assert!(!can_start(key), "{key:#x}");
        }
        assert!([F12, 0x70, 0x13, 0x2D].into_iter().all(can_start));
    }
}
