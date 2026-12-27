//! Terminal colors: Zed's One Dark / One Light terminal palette (assets/themes/one/one.json, `terminal.*`),
//! and the xterm 256-color cube for indexed colors.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use gpui_kit::{Hsla, Rgba};

/// 16 ANSI colors, then foreground, background, bright foreground, dim foreground.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    ansi: [u32; 16],
    dim: [u32; 8],
    foreground: u32,
    background: u32,
    bright_foreground: u32,
    dim_foreground: u32,
}

pub(crate) const ONE_DARK: Palette = Palette {
    ansi: [
        0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf, //
        0x636d83, 0xea858b, 0xaad581, 0xffd885, 0x85c1ff, 0xd398eb, 0x6ed5de, 0xfafafa,
    ],
    dim: [0x3b3f4a, 0xa7545a, 0x6d8f59, 0xb8985b, 0x457cad, 0x8d54a0, 0x3c818a, 0x8f969b],
    foreground: 0xabb2bf,
    background: 0x282c34,
    bright_foreground: 0xdce0e5,
    dim_foreground: 0x636d83,
};

pub(crate) const ONE_LIGHT: Palette = Palette {
    ansi: [
        0x000000, 0xde3e35, 0x3f953a, 0xd2b67c, 0x2f5af3, 0x950095, 0x0997b3, 0xbbbbbb, //
        0x000000, 0xde3e35, 0x3f953a, 0xd2b67c, 0x2f5af3, 0xa00095, 0x0bbcd6, 0xffffff,
    ],
    dim: [0x555555, 0x9c2b26, 0x2b6927, 0xa48c5a, 0x2140ab, 0x6a006a, 0x0a7b92, 0x888888],
    foreground: 0x2a2c33,
    background: 0xfafafa,
    bright_foreground: 0x2a2c33,
    dim_foreground: 0xbbbbbb,
};

fn to_hex(color: Hsla) -> u32 {
    let rgba = Rgba::from(color);
    let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u32;
    (channel(rgba.r) << 16) | (channel(rgba.g) << 8) | channel(rgba.b)
}

/// The ANSI palette for the theme's light or dark mode, with the theme's own background and text colour.
pub(crate) fn palette_for_theme(is_dark: bool, background: Hsla, foreground: Hsla, bright_foreground: Hsla) -> Palette {
    let base = if is_dark { ONE_DARK } else { ONE_LIGHT };
    Palette { background: to_hex(background), foreground: to_hex(foreground), bright_foreground: to_hex(bright_foreground), ..base }
}

fn hex(value: u32) -> Hsla {
    Rgba { r: ((value >> 16) & 0xff) as f32 / 255., g: ((value >> 8) & 0xff) as f32 / 255., b: (value & 0xff) as f32 / 255., a: 1. }.into()
}

fn rgb(color: Rgb) -> Hsla {
    hex(((color.r as u32) << 16) | ((color.g as u32) << 8) | color.b as u32)
}

impl Palette {
    pub(crate) fn background(&self) -> Hsla {
        hex(self.background)
    }

    pub(crate) fn foreground(&self) -> Hsla {
        hex(self.foreground)
    }

    /// One alacritty color to a GPUI color. Colors a program set with OSC 4/10/11 win.
    pub(crate) fn resolve(&self, color: Color, overrides: &Colors) -> Hsla {
        match color {
            Color::Spec(spec) => rgb(spec),
            Color::Named(named) => overrides[named].map(rgb).unwrap_or_else(|| hex(self.named(named))),
            Color::Indexed(index) => overrides[index as usize].map(rgb).unwrap_or_else(|| self.indexed(index)),
        }
    }

    pub(crate) fn rgb_of(&self, index: usize) -> Rgb {
        let value = match index {
            0..=15 => self.ansi[index],
            256 => self.foreground,
            257 => self.background,
            _ => self.foreground,
        };
        Rgb { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8 }
    }

    fn named(&self, named: NamedColor) -> u32 {
        match named {
            NamedColor::Foreground => self.foreground,
            NamedColor::Background => self.background,
            NamedColor::Cursor => self.foreground,
            NamedColor::BrightForeground => self.bright_foreground,
            NamedColor::DimForeground => self.dim_foreground,
            NamedColor::DimBlack => self.dim[0],
            NamedColor::DimRed => self.dim[1],
            NamedColor::DimGreen => self.dim[2],
            NamedColor::DimYellow => self.dim[3],
            NamedColor::DimBlue => self.dim[4],
            NamedColor::DimMagenta => self.dim[5],
            NamedColor::DimCyan => self.dim[6],
            NamedColor::DimWhite => self.dim[7],
            other => self.ansi[(other as usize).min(15)],
        }
    }

    fn indexed(&self, index: u8) -> Hsla {
        match index {
            0..=15 => hex(self.ansi[index as usize]),
            16..=231 => {
                let cube = index - 16;
                let level = |step: u8| if step == 0 { 0 } else { 55 + step as u32 * 40 };
                hex((level(cube / 36) << 16) | (level((cube / 6) % 6) << 8) | level(cube % 6))
            }
            _ => {
                let gray = 8 + (index - 232) as u32 * 10;
                hex((gray << 16) | (gray << 8) | gray)
            }
        }
    }
}
