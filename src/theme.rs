//! Adapt the composited page to the terminal at output time. A transparent
//! channel here means the terminal's own SGR default, including transparency.
use crate::paint::{Cell, IMAGE};
use crate::values::Color;
use std::time::Duration;
use terminal_colorsaurus::{color_palette, QueryOptions, ThemeMode};

#[derive(Clone, Copy)]
pub struct Theme {
    pub fg: Color,
    pub bg: Color,
    pub dark: bool,
}

impl Theme {
    pub fn detect(query: bool, preference: Option<bool>) -> Self {
        if query {
            let mut options = QueryOptions::default();
            options.timeout = Duration::from_millis(150);
            if let Ok(palette) = color_palette(options) {
                let rgb = |(r, g, b)| Color::rgb(r, g, b);
                return Self {
                    fg: rgb(palette.foreground.scale_to_8bit()),
                    bg: rgb(palette.background.scale_to_8bit()),
                    dark: palette.theme_mode() == ThemeMode::Dark,
                };
            }
        }

        // COLORFGBG may include a middle field. The last is the background.
        let index = std::env::var("COLORFGBG")
            .ok()
            .and_then(|s| s.rsplit(';').next()?.parse::<u8>().ok());
        let dark = match index {
            Some(i @ 0..=15) => !matches!(i, 7 | 9..=15),
            Some(i @ 16..=231) => {
                let n = i - 16;
                Color::rgb(n / 36 * 51, n / 6 % 6 * 51, n % 6 * 51).lum() < 0.5
            }
            Some(i) => i < 244,
            None => preference.unwrap_or(true),
        };
        let (fg, bg) = if dark {
            (Color::rgb(225, 225, 225), Color::rgb(24, 24, 24))
        } else {
            (Color::rgb(30, 30, 30), Color::rgb(250, 250, 250))
        };
        Self { fg, bg, dark }
    }

    pub fn panel(self, strength: f32) -> Color {
        self.fg.fade(strength).over(self.bg)
    }

    pub fn colors(self, cell: &Cell, page: Color) -> (Color, Color) {
        let default = Color::TRANSPARENT;
        let base = cell.bg == page;
        // Block image backgrounds hold actual pixels. Kitty encodes the image
        // ID in the foreground, which must survive even on a blank page.
        if cell.attr & IMAGE != 0 {
            return (cell.fg, cell.bg);
        }
        let bg = if base {
            default
        } else if chroma(cell.bg) < 40 {
            // Recreate neutral cards, table stripes and code panels as subtle
            // offsets from the user's background, even on opposite-theme sites.
            let distance = (cell.bg.lum() - page.lum()).abs();
            self.panel((0.05 + distance * 0.4).min(0.19))
        } else {
            cell.bg
        };
        if cell.img != 0 {
            return (cell.fg, bg);
        }
        let surface = if base { self.bg } else { bg };
        let neutral = chroma(cell.fg) < 48;
        let fg = if cell.fg == cell.bg {
            surface
        } else if cell.line != 0 {
            let rule = if neutral { self.panel(0.45) } else { cell.fg };
            readable(rule, surface, 2.0)
        } else if base && neutral && !(0.25..=0.70).contains(&cell.fg.lum()) {
            default
        } else {
            readable(cell.fg, surface, 4.5)
        };
        (fg, bg)
    }
}

fn chroma(c: Color) -> u8 {
    c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b)
}

fn luminance(c: Color) -> f32 {
    static LINEAR: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            let x = i as f32 / 255.0;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    0.2126 * LINEAR[c.r as usize] + 0.7152 * LINEAR[c.g as usize] + 0.0722 * LINEAR[c.b as usize]
}

// Keep readable accents intact. For low contrast, mix just enough white or
// black into the original color to reach the target contrast ratio.
pub fn readable(fg: Color, bg: Color, ratio: f32) -> Color {
    let b = luminance(bg) + 0.05;
    let enough = |c| {
        let f = luminance(c) + 0.05;
        f.max(b) >= ratio * f.min(b)
    };
    if enough(fg) {
        return fg;
    }
    let ink = if 1.05 / b > b / 0.05 {
        Color::rgb(255, 255, 255)
    } else {
        Color::rgb(0, 0, 0)
    };
    let mix = |a| Color { a, ..ink }.over(fg);
    let (mut lo, mut hi) = (0u8, 255u8);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if enough(mix(mid)) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    mix(hi)
}
