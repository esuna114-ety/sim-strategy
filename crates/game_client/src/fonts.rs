//! The client's fonts, compiled into the executable so the game is one file:
//! Noto Sans for text (with the degree sign, middle dot and minus that
//! Bevy's built-in font lacks) and the monochrome Noto Emoji for icons. Both
//! are under the SIL Open Font License (`assets/fonts/OFL.txt`).
//!
//! Every text uses a font list, text font first, emoji second, so an icon
//! can sit inside any label.

use std::sync::OnceLock;

use bevy::prelude::*;
use bevy::text::FontSource;

const REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSans-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");
const EMOJI: &[u8] = include_bytes!("../assets/fonts/NotoEmoji-Regular.ttf");

struct Fonts {
    regular: FontSource,
    bold: FontSource,
}

static FONTS: OnceLock<Fonts> = OnceLock::new();

/// Loads the fonts once, at startup, before anything spawns text.
pub fn load_fonts(mut fonts: ResMut<Assets<Font>>) {
    let regular = fonts.add(Font::from_bytes(REGULAR.to_vec()));
    let bold = fonts.add(Font::from_bytes(BOLD.to_vec()));
    let emoji = fonts.add(Font::from_bytes(EMOJI.to_vec()));
    let _ = FONTS.set(Fonts {
        regular: FontSource::list([
            FontSource::Handle(regular),
            FontSource::Handle(emoji.clone()),
        ]),
        bold: FontSource::list([FontSource::Handle(bold), FontSource::Handle(emoji)]),
    });
}

/// Text font with emoji fallback (Bevy's default font before startup).
pub fn regular() -> FontSource {
    FONTS
        .get()
        .map_or_else(FontSource::default, |f| f.regular.clone())
}

/// Bold text font with emoji fallback.
pub fn bold() -> FontSource {
    FONTS
        .get()
        .map_or_else(FontSource::default, |f| f.bold.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_fonts_are_real_font_files() {
        for data in [REGULAR, BOLD, EMOJI] {
            // TrueType files start with 0x00010000.
            assert_eq!(&data[..4], &[0, 1, 0, 0]);
        }
    }
}
