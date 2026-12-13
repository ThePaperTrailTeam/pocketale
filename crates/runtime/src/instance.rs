//! An instance of an object, with its built-in and own variables.

use std::collections::HashMap;

use pocketale_vm::Value;

pub const ALARMS: usize = 12;

#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    pub id: i32,
    pub object: i32,
    pub alive: bool,
    /// False after `instance_deactivate_*`.
    pub active: bool,
    pub vars: HashMap<u32, Value>,
    pub x: f64,
    pub y: f64,
    pub xprevious: f64,
    pub yprevious: f64,
    pub xstart: f64,
    pub ystart: f64,
    pub hspeed: f64,
    pub vspeed: f64,
    pub friction: f64,
    pub gravity: f64,
    pub gravity_direction: f64,
    pub sprite_index: f64,
    pub image_index: f64,
    pub image_speed: f64,
    pub image_xscale: f64,
    pub image_yscale: f64,
    pub image_angle: f64,
    pub image_alpha: f64,
    pub image_blend: f64,
    pub mask_index: f64,
    pub depth: f64,
    pub visible: bool,
    pub solid: bool,
    pub persistent: bool,
    pub alarm: [f64; ALARMS],
    pub path_index: f64,
    pub path_position: f64,
    pub path_positionprevious: f64,
    pub path_speed: f64,
    pub path_scale: f64,
    pub path_orientation: f64,
    /// 0 stop, 1 start again, 2 go on from the end, 3 go back.
    pub path_endaction: f64,
    /// The room point of the path point (0, 0).
    pub path_origin: [f64; 2],
    /// True while the instance is fully outside the room.
    pub outside: bool,
}

impl Instance {
    pub fn new(id: i32, object: i32, x: f64, y: f64) -> Instance {
        Instance {
            id,
            object,
            alive: true,
            active: true,
            vars: HashMap::new(),
            x,
            y,
            xprevious: x,
            yprevious: y,
            xstart: x,
            ystart: y,
            hspeed: 0.0,
            vspeed: 0.0,
            friction: 0.0,
            gravity: 0.0,
            gravity_direction: 270.0,
            sprite_index: -1.0,
            image_index: 0.0,
            image_speed: 1.0,
            image_xscale: 1.0,
            image_yscale: 1.0,
            image_angle: 0.0,
            image_alpha: 1.0,
            image_blend: 16_777_215.0,
            mask_index: -1.0,
            depth: 0.0,
            visible: true,
            solid: false,
            persistent: false,
            alarm: [-1.0; ALARMS],
            path_index: -1.0,
            path_position: 0.0,
            path_positionprevious: 0.0,
            path_speed: 0.0,
            path_scale: 1.0,
            path_orientation: 0.0,
            path_endaction: 0.0,
            path_origin: [0.0, 0.0],
            outside: false,
        }
    }

    pub fn speed(&self) -> f64 {
        self.hspeed.hypot(self.vspeed)
    }

    /// The direction of motion in degrees, counter-clockwise, 0 to the
    /// right, as in GameMaker (y grows down).
    pub fn direction(&self) -> f64 {
        if self.hspeed == 0.0 && self.vspeed == 0.0 {
            return 0.0;
        }
        (-self.vspeed)
            .atan2(self.hspeed)
            .to_degrees()
            .rem_euclid(360.0)
    }

    pub fn set_motion(&mut self, speed: f64, direction: f64) {
        let r = direction.to_radians();
        self.hspeed = speed * r.cos();
        self.vspeed = -speed * r.sin();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_and_speed_follow_gamemaker() {
        let mut i = Instance::new(1, 0, 0.0, 0.0);
        i.set_motion(2.0, 90.0);
        assert!(i.hspeed.abs() < 1e-9);
        assert!((i.vspeed + 2.0).abs() < 1e-9);
        assert!((i.direction() - 90.0).abs() < 1e-9);
        assert!((i.speed() - 2.0).abs() < 1e-9);
    }
}
