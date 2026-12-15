//! A fresh palette per picture. Initial registers follow the VT340 default
//! color map (DEC VT330/VT340 Graphics Programming, table 2-3).
use nocterm_vt::graphics::DecodeError;

pub(super) type Color = [u8; 4];

const BLACK: Color = [0, 0, 0, 255];
const INITIAL: [[u32; 3]; 16] = [
    [0, 0, 0],
    [20, 20, 80],
    [80, 13, 13],
    [20, 80, 20],
    [80, 20, 80],
    [20, 80, 80],
    [80, 80, 20],
    [53, 53, 53],
    [26, 26, 26],
    [33, 33, 60],
    [60, 26, 26],
    [33, 60, 33],
    [60, 33, 60],
    [33, 60, 60],
    [60, 60, 33],
    [80, 80, 80],
];

pub(super) struct Palette {
    registers: [Color; 256],
    active: Color,
}

impl Palette {
    pub(super) fn new() -> Self {
        let mut registers = [BLACK; 256];
        for (slot, [r, g, b]) in registers.iter_mut().zip(INITIAL) {
            *slot = rgb(r, g, b);
        }
        Self {
            registers,
            active: [255; 4],
        }
    }

    pub(super) fn select(&mut self, index: u32, definition: &[u32]) -> Result<(), DecodeError> {
        let register = self
            .registers
            .get_mut(index as usize)
            .ok_or(DecodeError::Limit)?;
        *register = match *definition {
            [] => *register,
            [2, r, g, b] if r.max(g).max(b) <= 100 => rgb(r, g, b),
            [1, hue, lightness, saturation] if hue <= 360 && lightness.max(saturation) <= 100 => {
                hls(hue, lightness, saturation)
            }
            _ => return Err(DecodeError::Invalid),
        };
        self.active = *register;
        Ok(())
    }

    pub(super) fn active(&self) -> Color {
        self.active
    }
}

fn rgb(red: u32, green: u32, blue: u32) -> Color {
    let channel = |value: u32| ((value * 255 + 50) / 100) as u8;
    [channel(red), channel(green), channel(blue), 255]
}

fn hls(hue: u32, lightness: u32, saturation: u32) -> Color {
    // DEC's hue wheel starts at blue. Rotate to red before mapping its
    // six sectors onto the chroma triangle of each channel.
    let sector = ((hue + 240) % 360) as f32 / 60.0;
    let light = lightness as f32 / 100.0;
    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * saturation as f32 / 100.0;
    let channel = |offset: f32| {
        let distance = ((sector + offset) % 6.0 - 3.0).abs();
        let value = light + chroma * ((distance - 1.0).clamp(0.0, 1.0) - 0.5);
        (value * 255.0).round() as u8
    };
    [channel(0.0), channel(4.0), channel(2.0), 255]
}
