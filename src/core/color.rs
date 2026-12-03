#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Color {
    /// The terminal's default colour (tmux `default`).
    Default,
    Rgb(Rgb),
}

impl Color {
    pub const fn hex(value: u32) -> Self {
        Self::Rgb(Rgb {
            r: (value >> 16) as u8,
            g: (value >> 8) as u8,
            b: value as u8,
        })
    }
}
