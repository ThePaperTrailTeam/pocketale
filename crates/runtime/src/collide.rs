//! Collisions between instances, by bounding box and by collision mask.
//!
//! GameMaker writes a mask for each sprite. A sprite with a rectangle
//! collision kind has a filled rectangle as its mask, so a test of the mask
//! gives the right answer for each kind.

use crate::game::Game;

/// The bounding box of an instance: left, top, right, bottom. Right and
/// bottom are the last pixels inside.
pub fn bbox(g: &Game, id: i32) -> [f64; 4] {
    let Some(i) = g.inst_any(id) else {
        return [0.0; 4];
    };
    let Some(s) = mask_sprite(g, id) else {
        return [i.x, i.y, i.x, i.y];
    };
    let [ml, mr, mb, mt] = s.margins;
    let (ox, oy) = (s.origin_x as f64, s.origin_y as f64);
    let (sx, sy) = (i.image_xscale, i.image_yscale);
    let x1 = i.x + (ml as f64 - ox) * sx;
    let x2 = i.x + (mr as f64 + 1.0 - ox) * sx;
    let y1 = i.y + (mt as f64 - oy) * sy;
    let y2 = i.y + (mb as f64 + 1.0 - oy) * sy;
    [x1.min(x2), y1.min(y2), x1.max(x2) - 1.0, y1.max(y2) - 1.0]
}

/// The sprite that gives the collision shape: the mask, or the sprite.
fn mask_sprite(g: &Game, id: i32) -> Option<&pocketale_gmdata::graphics::Sprite> {
    let i = g.inst_any(id)?;
    let spr = if i.mask_index >= 0.0 {
        i.mask_index
    } else {
        i.sprite_index
    };
    if spr < 0.0 {
        return None;
    }
    g.data.sprites.get(spr as usize)
}

/// True if the collision shape of the instance covers the room point.
/// An instance with no mask uses its bounding box.
pub fn covers(g: &Game, id: i32, x: f64, y: f64) -> bool {
    let b = bbox(g, id);
    if x < b[0] || x > b[2] + 1.0 || y < b[1] || y > b[3] + 1.0 {
        return false;
    }
    let (Some(i), Some(s)) = (g.inst_any(id), mask_sprite(g, id)) else {
        return true;
    };
    if s.masks.is_empty() {
        return true;
    }
    let (mut dx, mut dy) = (x - i.x, y - i.y);
    if i.image_angle != 0.0 {
        // Turn the point back by the angle of the instance. GameMaker
        // turns counter-clockwise on the screen, where y goes down.
        let a = i.image_angle.to_radians();
        let (c, s) = (a.cos(), a.sin());
        (dx, dy) = (dx * c - dy * s, dx * s + dy * c);
    }
    let lx = (dx / i.image_xscale + s.origin_x as f64).floor() as i64;
    let ly = (dy / i.image_yscale + s.origin_y as f64).floor() as i64;
    let frame = i.image_index.max(0.0) as usize;
    s.mask_bit(frame, lx, ly)
}

/// The pixels of a box, inclusive, as integer ranges.
fn pixels(b: [f64; 4]) -> (std::ops::RangeInclusive<i64>, std::ops::RangeInclusive<i64>) {
    (
        b[0].ceil() as i64..=b[2].floor() as i64,
        b[1].ceil() as i64..=b[3].floor() as i64,
    )
}

/// True if two instances collide.
pub fn instances(g: &Game, a: i32, b: i32) -> bool {
    let (ba, bb) = (bbox(g, a), bbox(g, b));
    let r = [
        ba[0].max(bb[0]),
        ba[1].max(bb[1]),
        ba[2].min(bb[2]),
        ba[3].min(bb[3]),
    ];
    if r[0] > r[2] || r[1] > r[3] {
        return false;
    }
    let (xs, ys) = pixels(r);
    for y in ys {
        for x in xs.clone() {
            let (px, py) = (x as f64, y as f64);
            if covers(g, a, px, py) && covers(g, b, px, py) {
                return true;
            }
        }
    }
    false
}

/// True if an instance collides with a rectangle (inclusive). With
/// `precise`, the mask decides, otherwise the bounding box.
pub fn rect(g: &Game, id: i32, r: [f64; 4], precise: bool) -> bool {
    let b = bbox(g, id);
    let o = [
        b[0].max(r[0]),
        b[1].max(r[1]),
        b[2].min(r[2]),
        b[3].min(r[3]),
    ];
    if o[0] > o[2] || o[1] > o[3] {
        return false;
    }
    if !precise {
        return true;
    }
    let (xs, ys) = pixels(o);
    ys.into_iter()
        .any(|y| xs.clone().any(|x| covers(g, id, x as f64, y as f64)))
}

/// True if an instance covers a point. With `precise`, the mask decides.
pub fn point(g: &Game, id: i32, x: f64, y: f64, precise: bool) -> bool {
    let b = bbox(g, id);
    if x < b[0] || x > b[2] + 1.0 || y < b[1] || y > b[3] + 1.0 {
        return false;
    }
    !precise || covers(g, id, x, y)
}

/// True if an instance touches the line from (x1, y1) to (x2, y2).
pub fn line(g: &Game, id: i32, p: [f64; 4], precise: bool) -> bool {
    let steps = (p[2] - p[0]).abs().max((p[3] - p[1]).abs()).ceil().max(1.0) as usize;
    (0..=steps).any(|k| {
        let t = k as f64 / steps as f64;
        point(
            g,
            id,
            p[0] + (p[2] - p[0]) * t,
            p[1] + (p[3] - p[1]) * t,
            precise,
        )
    })
}
