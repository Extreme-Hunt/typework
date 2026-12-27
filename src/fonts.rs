//! Fonts for texts in scripts that the font of Typework doesn't have. They come with Windows, are
//! large, and are only read when there is such a name.

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use std::{env, fs, path::PathBuf, sync::Arc};

/// Some letters of a script, and the files that have them. The first file that exists is used.
type Script = (&'static [(char, char)], &'static [&'static str]);

const SCRIPTS: [Script; 8] = [
    (&[('\u{2600}', '\u{27BF}'), ('\u{1F300}', '\u{1FAFF}')], &["seguisym.ttf"]),
    // Japanese goes before Chinese, because they share letters that look different in each.
    (&[('\u{3040}', '\u{30FF}'), ('\u{31F0}', '\u{31FF}')], &["YuGothR.ttc", "msgothic.ttc"]),
    (
        &[('\u{1100}', '\u{11FF}'), ('\u{3130}', '\u{318F}'), ('\u{AC00}', '\u{D7AF}')],
        &["malgun.ttf"],
    ),
    (
        &[
            ('\u{2E80}', '\u{303F}'),
            ('\u{3400}', '\u{9FFF}'),
            ('\u{F900}', '\u{FAFF}'),
            ('\u{FF00}', '\u{FFEF}'),
        ],
        &["msyh.ttc", "msjh.ttc", "simsun.ttc"],
    ),
    (
        &[
            ('\u{0590}', '\u{06FF}'),
            ('\u{0750}', '\u{077F}'),
            ('\u{FB1D}', '\u{FDFF}'),
            ('\u{FE70}', '\u{FEFF}'),
        ],
        &["segoeui.ttf", "tahoma.ttf"],
    ),
    (&[('\u{0E00}', '\u{0E7F}')], &["LeelawUI.ttf", "tahoma.ttf"]),
    (&[('\u{0900}', '\u{0DFF}')], &["Nirmala.ttc", "Nirmala.ttf"]),
    (&[('\u{0530}', '\u{058F}'), ('\u{10A0}', '\u{10FF}')], &["sylfaen.ttf", "segoeui.ttf"]),
];

#[derive(Default)]
pub struct Extra {
    /// Which scripts have been looked for, also those without a file.
    done: [bool; SCRIPTS.len()],
    found: Vec<(&'static str, Arc<FontData>)>,
}

fn has(script: &Script, text: &str) -> bool {
    // Nearly all text is only this, and it is looked at for every frame.
    !text.is_ascii()
        && text.chars().any(|c| script.0.iter().any(|(first, last)| (*first..=*last).contains(&c)))
}

impl Extra {
    /// Adds what these texts need.
    pub fn cover<'a>(&mut self, ctx: &Context, texts: impl Iterator<Item = &'a str> + Clone) {
        let mut changed = false;
        for (script, done) in SCRIPTS.iter().zip(&mut self.done) {
            if *done || !texts.clone().any(|text| has(script, text)) {
                continue;
            }
            *done = true;
            if script.1.iter().any(|file| self.found.iter().any(|(name, _)| name == file)) {
                continue;
            }
            let read = |file: &&'static str| Some((*file, fs::read(folder().join(file)).ok()?));
            if let Some((file, bytes)) = script.1.iter().find_map(read) {
                self.found.push((file, FontData::from_owned(bytes).into()));
                changed = true;
            }
        }
        if changed {
            ctx.set_fonts(self.add_to(crate::ui::fonts()));
        }
    }

    /// Behind the others, so that they only get the letters that those don't have.
    fn add_to(&self, mut fonts: FontDefinitions) -> FontDefinitions {
        for (name, data) in &self.found {
            fonts.font_data.insert((*name).into(), data.clone());
            for family in [FontFamily::Proportional, crate::ui::strong()] {
                fonts.families.entry(family).or_default().push((*name).into());
            }
        }
        fonts
    }
}

fn folder() -> PathBuf {
    PathBuf::from(env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("Fonts")
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::FontId;

    #[test]
    fn names_in_every_script_have_letters() {
        for (name, files) in [
            ("Mining", 0),
            ("😀👍🎉", 1),
            ("Größe, Рыбалка", 0),
            // The characters could be Chinese as well.
            ("鉱山クリック", 2),
            ("挖矿", 1),
            ("채굴", 1),
            ("כרייה", 1),
            ("تعدين", 1),
            ("ขุด", 1),
            ("खनन", 1),
            ("採掘する 채굴", 3),
        ] {
            let ctx = Context::default();
            ctx.set_fonts(crate::ui::fonts());
            let draws = || {
                ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
                ctx.fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(16.0), name))
            };
            assert_eq!(draws(), files == 0, "{name}");
            let mut extra = Extra::default();
            for _ in 0..2 {
                extra.cover(&ctx, [name].into_iter());
                assert_eq!(extra.found.len(), files, "{name}");
            }
            assert!(draws(), "{name}");
        }
    }
}
