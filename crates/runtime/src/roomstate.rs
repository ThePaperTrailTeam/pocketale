//! The state of the current room that the game can change: the views, the
//! backgrounds, the colour and the speed.

use pocketale_gmdata::world::RoomData;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ViewState {
    pub visible: bool,
    /// The part of the room that the view shows: x, y, width, height.
    pub view: [f64; 4],
    /// The part of the window: x, y, width, height.
    pub port: [f64; 4],
    pub hborder: f64,
    pub vborder: f64,
    /// The most the view moves in one frame, or -1 for no limit.
    pub hspeed: f64,
    pub vspeed: f64,
    /// The object or instance that the view follows, or -1.
    pub object: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BackgroundState {
    pub visible: bool,
    pub foreground: bool,
    pub index: i32,
    pub x: f64,
    pub y: f64,
    pub htiled: bool,
    pub vtiled: bool,
    pub hspeed: f64,
    pub vspeed: f64,
    pub xscale: f64,
    pub yscale: f64,
    pub alpha: f64,
    pub blend: u32,
}

/// A change of the tiles of one depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileLayer {
    pub depth: i32,
    pub visible: bool,
    pub shift: [f64; 2],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoomState {
    /// The tile depths that the game hid or moved.
    pub tile_layers: Vec<TileLayer>,
    pub view_enabled: bool,
    pub views: [ViewState; 8],
    pub backgrounds: [BackgroundState; 8],
    pub colour: u32,
    pub show_colour: bool,
    pub speed: f64,
}

impl RoomState {
    /// The state of a room when the game enters it. A room stores all 8
    /// views, also when it does not use them. Bit 1 of the room flags turns
    /// views on.
    pub fn of(data: &RoomData) -> RoomState {
        let mut s = RoomState {
            view_enabled: data.flags & 1 != 0,
            colour: data.background_color & 0xFF_FFFF,
            show_colour: data.draw_background_color,
            speed: data.speed.max(1) as f64,
            ..Default::default()
        };
        let (w, h) = (data.width as f64, data.height as f64);
        for (k, v) in s.views.iter_mut().enumerate() {
            *v = match data.views.get(k) {
                Some(rv) => ViewState {
                    visible: rv.enabled,
                    view: rv.view.map(f64::from),
                    port: rv.port.map(f64::from),
                    hborder: rv.border[0] as f64,
                    vborder: rv.border[1] as f64,
                    hspeed: rv.speed[0] as f64,
                    vspeed: rv.speed[1] as f64,
                    object: rv.object,
                },
                None => ViewState {
                    view: [0.0, 0.0, w, h],
                    port: [0.0, 0.0, w, h],
                    hspeed: -1.0,
                    vspeed: -1.0,
                    object: -1,
                    ..Default::default()
                },
            };
        }
        for (k, b) in s.backgrounds.iter_mut().enumerate() {
            *b = match data.backgrounds.get(k) {
                Some(rb) => BackgroundState {
                    visible: rb.enabled,
                    foreground: rb.foreground,
                    index: rb.background,
                    x: rb.x as f64,
                    y: rb.y as f64,
                    htiled: rb.tile_x,
                    vtiled: rb.tile_y,
                    hspeed: rb.speed_x as f64,
                    vspeed: rb.speed_y as f64,
                    xscale: 1.0,
                    yscale: 1.0,
                    alpha: 1.0,
                    blend: 0xFF_FFFF,
                },
                None => BackgroundState {
                    index: -1,
                    xscale: 1.0,
                    yscale: 1.0,
                    alpha: 1.0,
                    blend: 0xFF_FFFF,
                    ..Default::default()
                },
            };
        }
        s
    }

    /// The layer of a depth, made when the game first changes it.
    pub fn tile_layer(&mut self, depth: i32) -> &mut TileLayer {
        let i = match self.tile_layers.iter().position(|l| l.depth == depth) {
            Some(i) => i,
            None => {
                self.tile_layers.push(TileLayer {
                    depth,
                    visible: true,
                    shift: [0.0, 0.0],
                });
                self.tile_layers.len() - 1
            }
        };
        &mut self.tile_layers[i]
    }

    /// The visibility and the shift of the tiles of a depth.
    pub fn tile_state(&self, depth: i32) -> (bool, [f64; 2]) {
        self.tile_layers
            .iter()
            .find(|l| l.depth == depth)
            .map_or((true, [0.0, 0.0]), |l| (l.visible, l.shift))
    }

    /// The view that the window shows: the first visible view, when views
    /// are on.
    pub fn shown_view(&self) -> Option<&ViewState> {
        if !self.view_enabled {
            return None;
        }
        self.views.iter().find(|v| v.visible)
    }
}
