//! Draw commands. The runtime records them for each frame. The renderer
//! draws them in order.

/// A colour as GameMaker stores it: 0xBBGGRR.
pub type Colour = u32;

#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    Sprite {
        sprite: i32,
        frame: i32,
        x: f64,
        y: f64,
        xscale: f64,
        yscale: f64,
        angle: f64,
        colour: Colour,
        alpha: f64,
    },
    /// Part of a sprite frame, from (left, top) with size (w, h).
    SpritePart {
        sprite: i32,
        frame: i32,
        part: [f64; 4],
        x: f64,
        y: f64,
        xscale: f64,
        yscale: f64,
        colour: Colour,
        alpha: f64,
    },
    Background {
        background: i32,
        x: f64,
        y: f64,
        xscale: f64,
        yscale: f64,
        alpha: f64,
        colour: u32,
        /// Repeat the image across the view: horizontal, vertical.
        tiled: [bool; 2],
    },
    BackgroundPart {
        background: i32,
        part: [f64; 4],
        x: f64,
        y: f64,
        xscale: f64,
        yscale: f64,
        colour: Colour,
        alpha: f64,
    },
    Text {
        font: i32,
        x: f64,
        y: f64,
        text: String,
        xscale: f64,
        yscale: f64,
        angle: f64,
        colour: Colour,
        alpha: f64,
        halign: u8,
        valign: u8,
    },
    Rect {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        colour: Colour,
        alpha: f64,
        outline: bool,
    },
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        width: f64,
        colour: Colour,
        alpha: f64,
    },
    Circle {
        x: f64,
        y: f64,
        r: f64,
        colour: Colour,
        alpha: f64,
        outline: bool,
    },
    Ellipse {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        colour: Colour,
        alpha: f64,
        outline: bool,
    },
    Triangle {
        points: [f64; 6],
        colour: Colour,
        alpha: f64,
        outline: bool,
    },
    Clear {
        colour: Colour,
        alpha: f64,
    },
}
