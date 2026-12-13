//! Turns draw commands into textured triangles in window coordinates.
//!
//! A texture index of `None` means the white texture, for solid shapes.

use std::collections::HashMap;

use pocketale_gmdata::graphics::{Font, SingleImage, Sprite};
use pocketale_pack::graphics::{Graphics, Item};
use pocketale_runtime::{draw::DrawCmd, text};

pub const WIDTH: f32 = 640.0;
pub const HEIGHT: f32 = 480.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 2],
    /// Texture coordinates from 0 to 1.
    pub uv: [f32; 2],
    pub colour: [f32; 4],
}

/// Triangles that use one texture.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Batch {
    pub texture: Option<u16>,
    pub vertices: Vec<Vertex>,
}

/// The view that maps room coordinates to the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewMap {
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
}

impl ViewMap {
    pub const IDENTITY: ViewMap = ViewMap {
        x: 0.0,
        y: 0.0,
        sx: 1.0,
        sy: 1.0,
    };

    /// The map for a view rectangle that fills the window.
    pub fn of_view(view: [f64; 4]) -> ViewMap {
        let (w, h) = (view[2].max(1.0) as f32, view[3].max(1.0) as f32);
        ViewMap {
            x: view[0] as f32,
            y: view[1] as f32,
            sx: WIDTH / w,
            sy: HEIGHT / h,
        }
    }

    /// The map for the view that the room shows, or the identity when
    /// views are off.
    pub fn of_room(room: &pocketale_runtime::roomstate::RoomState) -> ViewMap {
        room.shown_view()
            .map_or(ViewMap::IDENTITY, |v| ViewMap::of_view(v.view))
    }

    fn apply(&self, p: [f32; 2]) -> [f32; 2] {
        [(p[0] - self.x) * self.sx, (p[1] - self.y) * self.sy]
    }
}

/// A GameMaker colour (0xBBGGRR) and an alpha as RGBA from 0 to 1.
pub fn rgba(colour: u32, alpha: f64) -> [f32; 4] {
    let ch = |s: u32| ((colour >> s) & 0xFF) as f32 / 255.0;
    [ch(0), ch(8), ch(16), alpha.clamp(0.0, 1.0) as f32]
}

/// The tables the builder needs to find the image of an asset.
pub struct Assets<'a> {
    pub graphics: &'a Graphics,
    pub sprites: &'a [Sprite],
    pub backgrounds: &'a [SingleImage],
    pub fonts: &'a [Font],
    /// The index of each item in `graphics.items` by its page item offset.
    pub items: HashMap<u32, usize>,
}

impl<'a> Assets<'a> {
    pub fn new(
        graphics: &'a Graphics,
        sprites: &'a [Sprite],
        backgrounds: &'a [SingleImage],
        fonts: &'a [Font],
    ) -> Assets<'a> {
        let items = graphics
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| (it.page_item, i))
            .collect();
        Assets {
            graphics,
            sprites,
            backgrounds,
            fonts,
            items,
        }
    }

    fn item(&self, page_item: usize) -> Option<&Item> {
        self.graphics
            .items
            .get(*self.items.get(&(page_item as u32))?)
    }

    fn sprite_item(&self, sprite: i32, frame: i32) -> Option<(&Sprite, &Item)> {
        let s = self.sprites.get(usize::try_from(sprite).ok()?)?;
        if s.frames.is_empty() {
            return None;
        }
        let f = frame.rem_euclid(s.frames.len() as i32) as usize;
        Some((s, self.item(s.frames[f])?))
    }
}

/// Collects triangles and starts a new batch when the texture changes.
#[derive(Default)]
pub struct Builder {
    pub batches: Vec<Batch>,
    /// Draw commands the builder cannot draw yet (text).
    pub skipped: usize,
}

impl Builder {
    fn batch(&mut self, texture: Option<u16>) -> &mut Vec<Vertex> {
        if self.batches.last().is_none_or(|b| b.texture != texture) {
            self.batches.push(Batch {
                texture,
                vertices: Vec::new(),
            });
        }
        let last = self.batches.len() - 1;
        &mut self.batches[last].vertices
    }

    /// Adds a quad from four corners (in order: top-left, top-right,
    /// bottom-right, bottom-left) and four texture coordinates.
    fn quad(
        &mut self,
        texture: Option<u16>,
        corners: [[f32; 2]; 4],
        uv: [[f32; 2]; 4],
        colour: [f32; 4],
    ) {
        let v = |i: usize| Vertex {
            pos: corners[i],
            uv: uv[i],
            colour,
        };
        let tri = [v(0), v(1), v(2), v(0), v(2), v(3)];
        self.batch(texture).extend(tri);
    }

    fn solid_rect(&mut self, view: &ViewMap, r: [f32; 4], colour: [f32; 4]) {
        let c = [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]].map(|p| view.apply(p));
        self.quad(None, c, [[0.0; 2]; 4], colour);
    }

    /// Draws the rectangle (sx, sy, sw, sh) of an item's bounding box with
    /// its top-left at room point `at`, scaled and turned about `pivot`.
    #[allow(clippy::too_many_arguments)]
    fn item_part(
        &mut self,
        assets: &Assets<'_>,
        view: &ViewMap,
        item: &Item,
        part: [f32; 4],
        at: [f32; 2],
        scale: [f32; 2],
        angle: f32,
        pivot: [f32; 2],
        colour: [f32; 4],
    ) {
        let p = item.placement;
        // The part of the item image that falls inside `part`.
        let (tx, ty) = (p.target_x as f32, p.target_y as f32);
        let x0 = part[0].max(tx);
        let y0 = part[1].max(ty);
        let x1 = (part[0] + part[2]).min(tx + item.w as f32);
        let y1 = (part[1] + part[3]).min(ty + item.h as f32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let Some(atlas) = assets.graphics.atlases.get(item.atlas as usize) else {
            return;
        };
        let (aw, ah) = (atlas.width.max(1) as f32, atlas.height.max(1) as f32);
        let u0 = (item.x as f32 + x0 - tx) / aw;
        let v0 = (item.y as f32 + y0 - ty) / ah;
        let u1 = (item.x as f32 + x1 - tx) / aw;
        let v1 = (item.y as f32 + y1 - ty) / ah;
        // Corners in room space before the turn.
        let room = |x: f32, y: f32| {
            [
                at[0] + (x - part[0]) * scale[0],
                at[1] + (y - part[1]) * scale[1],
            ]
        };
        let (s, c) = (-angle.to_radians()).sin_cos();
        let turn = |q: [f32; 2]| {
            let (dx, dy) = (q[0] - pivot[0], q[1] - pivot[1]);
            [pivot[0] + dx * c - dy * s, pivot[1] + dx * s + dy * c]
        };
        let corners =
            [room(x0, y0), room(x1, y0), room(x1, y1), room(x0, y1)].map(|q| view.apply(turn(q)));
        self.quad(
            Some(item.atlas),
            corners,
            [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
            colour,
        );
    }

    pub fn add(&mut self, assets: &Assets<'_>, view: &ViewMap, cmd: &DrawCmd) {
        match cmd {
            DrawCmd::Sprite {
                sprite,
                frame,
                x,
                y,
                xscale,
                yscale,
                angle,
                colour,
                alpha,
            } => {
                let Some((s, item)) = assets.sprite_item(*sprite, *frame) else {
                    return;
                };
                let (sx, sy) = (*xscale as f32, *yscale as f32);
                let pos = [*x as f32, *y as f32];
                let at = [
                    pos[0] - s.origin_x as f32 * sx,
                    pos[1] - s.origin_y as f32 * sy,
                ];
                let full = [0.0, 0.0, s.width as f32, s.height as f32];
                self.item_part(
                    assets,
                    view,
                    item,
                    full,
                    at,
                    [sx, sy],
                    *angle as f32,
                    pos,
                    rgba(*colour, *alpha),
                );
            }
            DrawCmd::SpritePart {
                sprite,
                frame,
                part,
                x,
                y,
                xscale,
                yscale,
                colour,
                alpha,
            } => {
                let Some((_, item)) = assets.sprite_item(*sprite, *frame) else {
                    return;
                };
                let part = part.map(|v| v as f32);
                let at = [*x as f32, *y as f32];
                self.item_part(
                    assets,
                    view,
                    item,
                    part,
                    at,
                    [*xscale as f32, *yscale as f32],
                    0.0,
                    at,
                    rgba(*colour, *alpha),
                );
            }
            DrawCmd::Background {
                background,
                x,
                y,
                xscale,
                yscale,
                alpha,
                colour,
                tiled,
            } => {
                let Some(item) = bg_item(assets, *background) else {
                    return;
                };
                let p = item.placement;
                let full = [0.0, 0.0, p.bound_w as f32, p.bound_h as f32];
                let scale = [*xscale as f32, *yscale as f32];
                let size = [full[2] * scale[0], full[3] * scale[1]];
                // The part of the room that the window shows.
                let seen = [view.x, view.y, WIDTH / view.sx, HEIGHT / view.sy];
                let starts = |at: f32, size: f32, tiled: bool, from: f32, len: f32| {
                    if !tiled || size <= 0.0 {
                        return vec![at];
                    }
                    let first = at - ((at - from) / size).ceil() * size;
                    let n = (len / size).ceil() as usize + 2;
                    (0..n).map(|i| first + i as f32 * size).collect()
                };
                let xs = starts(*x as f32, size[0], tiled[0], seen[0], seen[2]);
                let ys = starts(*y as f32, size[1], tiled[1], seen[1], seen[3]);
                for &ty in &ys {
                    for &tx in &xs {
                        let at = [tx, ty];
                        self.item_part(
                            assets,
                            view,
                            item,
                            full,
                            at,
                            scale,
                            0.0,
                            at,
                            rgba(*colour, *alpha),
                        );
                    }
                }
            }
            DrawCmd::BackgroundPart {
                background,
                part,
                x,
                y,
                xscale,
                yscale,
                colour,
                alpha,
            } => {
                let Some(item) = bg_item(assets, *background) else {
                    return;
                };
                let at = [*x as f32, *y as f32];
                let part = part.map(|v| v as f32);
                self.item_part(
                    assets,
                    view,
                    item,
                    part,
                    at,
                    [*xscale as f32, *yscale as f32],
                    0.0,
                    at,
                    rgba(*colour, *alpha),
                );
            }
            DrawCmd::Rect {
                x1,
                y1,
                x2,
                y2,
                colour,
                alpha,
                outline,
            } => {
                let (a, b) = ((*x1).min(*x2) as f32, (*y1).min(*y2) as f32);
                let (c, d) = ((*x1).max(*x2) as f32 + 1.0, (*y1).max(*y2) as f32 + 1.0);
                let col = rgba(*colour, *alpha);
                if *outline {
                    for r in [
                        [a, b, c, b + 1.0],
                        [a, d - 1.0, c, d],
                        [a, b, a + 1.0, d],
                        [c - 1.0, b, c, d],
                    ] {
                        self.solid_rect(view, r, col);
                    }
                } else {
                    self.solid_rect(view, [a, b, c, d], col);
                }
            }
            DrawCmd::Line {
                x1,
                y1,
                x2,
                y2,
                width,
                colour,
                alpha,
            } => {
                let (ax, ay, bx, by) = (*x1 as f32, *y1 as f32, *x2 as f32, *y2 as f32);
                let len = (bx - ax).hypot(by - ay).max(0.0001);
                let w = (*width as f32).max(1.0) / 2.0;
                let (nx, ny) = (-(by - ay) / len * w, (bx - ax) / len * w);
                let c = [
                    [ax + nx, ay + ny],
                    [bx + nx, by + ny],
                    [bx - nx, by - ny],
                    [ax - nx, ay - ny],
                ]
                .map(|p| view.apply(p));
                self.quad(None, c, [[0.0; 2]; 4], rgba(*colour, *alpha));
            }
            DrawCmd::Ellipse {
                x1,
                y1,
                x2,
                y2,
                colour,
                alpha,
                outline,
            } => {
                let (cx, cy) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
                let (rx, ry) = (((x2 - x1) / 2.0).abs(), ((y2 - y1) / 2.0).abs());
                let n = 24;
                let pt = |i: usize, sx: f64, sy: f64| {
                    let t = i as f64 / n as f64 * std::f64::consts::TAU;
                    [cx + sx * t.cos(), cy + sy * t.sin()]
                };
                for i in 0..n {
                    let (a, b) = (pt(i, rx, ry), pt(i + 1, rx, ry));
                    let cmd = if *outline {
                        DrawCmd::Line {
                            x1: a[0],
                            y1: a[1],
                            x2: b[0],
                            y2: b[1],
                            width: 1.0,
                            colour: *colour,
                            alpha: *alpha,
                        }
                    } else {
                        DrawCmd::Triangle {
                            points: [cx, cy, a[0], a[1], b[0], b[1]],
                            colour: *colour,
                            alpha: *alpha,
                            outline: false,
                        }
                    };
                    self.add(assets, view, &cmd);
                }
            }
            DrawCmd::Triangle {
                points: p,
                colour,
                alpha,
                outline,
            } => {
                let pts = [[p[0], p[1]], [p[2], p[3]], [p[4], p[5]]];
                if *outline {
                    for k in 0..3 {
                        let (a, b) = (pts[k], pts[(k + 1) % 3]);
                        let line = DrawCmd::Line {
                            x1: a[0],
                            y1: a[1],
                            x2: b[0],
                            y2: b[1],
                            width: 1.0,
                            colour: *colour,
                            alpha: *alpha,
                        };
                        self.add(assets, view, &line);
                    }
                } else {
                    let col = rgba(*colour, *alpha);
                    let tri = pts.map(|q| Vertex {
                        pos: view.apply([q[0] as f32, q[1] as f32]),
                        uv: [0.0; 2],
                        colour: col,
                    });
                    self.batch(None).extend(tri);
                }
            }
            DrawCmd::Circle {
                x,
                y,
                r,
                colour,
                alpha,
                outline,
            } => {
                let (cx, cy, r) = (*x as f32, *y as f32, *r as f32);
                let col = rgba(*colour, *alpha);
                let n = 24;
                let pt = |i: usize, rr: f32| {
                    let t = i as f32 / n as f32 * std::f32::consts::TAU;
                    view.apply([cx + rr * t.cos(), cy + rr * t.sin()])
                };
                for i in 0..n {
                    let inner = if *outline { (r - 1.0).max(0.0) } else { 0.0 };
                    let c = [pt(i, inner), pt(i, r), pt(i + 1, r), pt(i + 1, inner)];
                    self.quad(None, c, [[0.0; 2]; 4], col);
                }
            }
            DrawCmd::Clear { colour, alpha } => {
                let c = [[0.0, 0.0], [WIDTH, 0.0], [WIDTH, HEIGHT], [0.0, HEIGHT]];
                self.quad(None, c, [[0.0; 2]; 4], rgba(*colour, *alpha));
            }
            DrawCmd::Text {
                font,
                x,
                y,
                text: s,
                xscale,
                yscale,
                angle,
                colour,
                alpha,
                halign,
                valign,
            } => {
                let font = usize::try_from(*font)
                    .ok()
                    .and_then(|f| assets.fonts.get(f));
                let Some((font, item)) = font.and_then(|f| Some((f, assets.item(f.page_item?)?)))
                else {
                    self.skipped += 1;
                    return;
                };
                let lines = text::lines(s);
                let lh = text::line_height(font) as f32;
                let (sx, sy) = (
                    *xscale as f32 * font.scale[0],
                    *yscale as f32 * font.scale[1],
                );
                let pivot = [*x as f32, *y as f32];
                let total = lh * lines.len() as f32;
                let top = match valign {
                    1 => -total / 2.0,
                    2 => -total,
                    _ => 0.0,
                };
                let col = rgba(*colour, *alpha);
                for (n, line) in lines.iter().enumerate() {
                    let w = text::line_width(font, line) as f32;
                    let mut pen = match halign {
                        1 => -w / 2.0,
                        2 => -w,
                        _ => 0.0,
                    };
                    let line_y = top + n as f32 * lh;
                    for c in line.chars() {
                        let Some(g) = text::glyph(font, c) else {
                            continue;
                        };
                        let part = [g.x as f32, g.y as f32, g.w as f32, g.h as f32];
                        let at = [
                            pivot[0] + (pen + g.offset as f32) * sx,
                            pivot[1] + line_y * sy,
                        ];
                        self.item_part(
                            assets,
                            view,
                            item,
                            part,
                            at,
                            [sx, sy],
                            *angle as f32,
                            pivot,
                            col,
                        );
                        pen += g.shift as f32;
                    }
                }
            }
        }
    }
}

fn bg_item<'a>(assets: &'a Assets<'_>, background: i32) -> Option<&'a Item> {
    let bg = assets.backgrounds.get(usize::try_from(background).ok()?)?;
    assets.item(bg.page_item?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_pack::graphics::{Atlas, Placement};

    /// One 8x8 atlas with one item: a 4x4 image at (2, 2) in the atlas,
    /// placed at (1, 1) inside a 6x6 bounding box.
    fn graphics() -> Graphics {
        Graphics {
            atlases: vec![Atlas {
                width: 8,
                height: 8,
                bits: 1,
                palette: vec![[0; 4], [255; 4]],
                data: vec![0; 8],
            }],
            items: vec![Item {
                page_item: 500,
                atlas: 0,
                x: 2,
                y: 2,
                w: 4,
                h: 4,
                placement: Placement {
                    target_x: 1,
                    target_y: 1,
                    target_w: 4,
                    target_h: 4,
                    bound_w: 6,
                    bound_h: 6,
                },
            }],
        }
    }

    fn sprite(origin: (i32, i32)) -> Sprite {
        Sprite {
            name: "s".into(),
            width: 6,
            height: 6,
            margins: [0, 5, 5, 0],
            bbox_mode: 0,
            origin_x: origin.0,
            origin_y: origin.1,
            frames: vec![500],
            special: false,
            sep_masks: 0,
            masks: Vec::new(),
        }
    }

    fn sprite_cmd(x: f64, y: f64, xscale: f64, angle: f64) -> DrawCmd {
        DrawCmd::Sprite {
            sprite: 0,
            frame: 0,
            x,
            y,
            xscale,
            yscale: xscale,
            angle,
            colour: 0xFF_FFFF,
            alpha: 1.0,
        }
    }

    #[test]
    fn a_sprite_lands_at_its_position_minus_the_origin_plus_the_crop() {
        let g = graphics();
        let sprites = [sprite((3, 3))];
        let assets = Assets::new(&g, &sprites, &[], &[]);
        let mut b = Builder::default();
        b.add(
            &assets,
            &ViewMap::IDENTITY,
            &sprite_cmd(10.0, 20.0, 1.0, 0.0),
        );
        let v = &b.batches[0].vertices;
        assert_eq!(b.batches[0].texture, Some(0));
        // Top-left: 10 - 3 + 1 = 8, 20 - 3 + 1 = 18. The image is 4 wide.
        assert_eq!(v[0].pos, [8.0, 18.0]);
        assert_eq!(v[2].pos, [12.0, 22.0]);
        assert_eq!(v[0].uv, [0.25, 0.25]);
        assert_eq!(v[2].uv, [0.75, 0.75]);
    }

    #[test]
    fn a_tiled_background_covers_the_view_and_a_plain_one_draws_once() {
        let g = graphics();
        let bgs = [SingleImage {
            name: "b".into(),
            page_item: Some(500),
        }];
        let assets = Assets::new(&g, &[], &bgs, &[]);
        let cmd = |tiled| DrawCmd::Background {
            background: 0,
            x: 2.0,
            y: 0.0,
            xscale: 1.0,
            yscale: 1.0,
            alpha: 1.0,
            colour: 0xFF_FFFF,
            tiled,
        };
        // The view shows 12 by 6 room pixels. The image is 6 by 6.
        let view = ViewMap::of_view([0.0, 0.0, 12.0, 6.0]);
        let mut plain = Builder::default();
        plain.add(&assets, &view, &cmd([false, false]));
        assert_eq!(plain.batches[0].vertices.len(), 6);
        let mut tiled = Builder::default();
        tiled.add(&assets, &view, &cmd([true, false]));
        let lefts: Vec<f32> = tiled.batches[0]
            .vertices
            .chunks(6)
            .map(|q| q[0].pos[0] / view.sx - 1.0)
            .collect();
        // Tiles start at -4, 2, 8 and 14: the first covers the left edge.
        assert_eq!(lefts[..3], [-4.0, 2.0, 8.0]);
        assert!(lefts.iter().all(|&x| x < 12.0 + 6.0));
    }

    #[test]
    fn a_solid_triangle_is_three_vertices_and_an_outline_is_three_lines() {
        let g = graphics();
        let assets = Assets::new(&g, &[], &[], &[]);
        let tri = |outline| DrawCmd::Triangle {
            points: [0.0, 0.0, 4.0, 0.0, 0.0, 4.0],
            colour: 0xFF,
            alpha: 1.0,
            outline,
        };
        let mut b = Builder::default();
        b.add(&assets, &ViewMap::IDENTITY, &tri(false));
        assert_eq!(b.batches[0].vertices.len(), 3);
        assert_eq!(b.batches[0].vertices[1].pos, [4.0, 0.0]);
        let mut b = Builder::default();
        b.add(&assets, &ViewMap::IDENTITY, &tri(true));
        assert_eq!(b.batches[0].vertices.len(), 18);
    }

    #[test]
    fn the_view_scales_room_points_to_the_window() {
        let g = graphics();
        let sprites = [sprite((0, 0))];
        let assets = Assets::new(&g, &sprites, &[], &[]);
        let mut b = Builder::default();
        let view = ViewMap::of_view([100.0, 50.0, 320.0, 240.0]);
        b.add(&assets, &view, &sprite_cmd(100.0, 50.0, 1.0, 0.0));
        // (100 + 1 - 100) * 2 = 2.
        assert_eq!(b.batches[0].vertices[0].pos, [2.0, 2.0]);
    }

    #[test]
    fn a_turn_of_90_degrees_turns_counter_clockwise_on_screen() {
        let g = graphics();
        let sprites = [sprite((0, 0))];
        let assets = Assets::new(&g, &sprites, &[], &[]);
        let mut b = Builder::default();
        b.add(
            &assets,
            &ViewMap::IDENTITY,
            &sprite_cmd(0.0, 0.0, 1.0, 90.0),
        );
        // The top-right corner (5, 1) of the image goes up: to (1, -5).
        let tr = b.batches[0].vertices[1].pos;
        assert!(
            (tr[0] - 1.0).abs() < 1e-4 && (tr[1] + 5.0).abs() < 1e-4,
            "{tr:?}"
        );
    }

    #[test]
    fn a_part_outside_the_image_draws_nothing() {
        let g = graphics();
        let sprites = [sprite((0, 0))];
        let assets = Assets::new(&g, &sprites, &[], &[]);
        let mut b = Builder::default();
        let cmd = DrawCmd::SpritePart {
            sprite: 0,
            frame: 0,
            part: [5.0, 5.0, 1.0, 1.0],
            x: 0.0,
            y: 0.0,
            xscale: 1.0,
            yscale: 1.0,
            colour: 0xFF_FFFF,
            alpha: 1.0,
        };
        b.add(&assets, &ViewMap::IDENTITY, &cmd);
        assert!(b.batches.is_empty());
    }

    #[test]
    fn colours_are_blue_green_red_in_gamemaker() {
        assert_eq!(rgba(0x0000FF, 1.0), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(rgba(0xFF0000, 0.5), [0.0, 0.0, 1.0, 0.5]);
    }

    #[test]
    fn solid_shapes_use_the_white_texture_and_text_is_counted() {
        let g = graphics();
        let assets = Assets::new(&g, &[], &[], &[]);
        let mut b = Builder::default();
        let rect = DrawCmd::Rect {
            x1: 0.0,
            y1: 0.0,
            x2: 9.0,
            y2: 9.0,
            colour: 0,
            alpha: 1.0,
            outline: false,
        };
        b.add(&assets, &ViewMap::IDENTITY, &rect);
        assert_eq!(b.batches[0].texture, None);
        assert_eq!(b.batches[0].vertices[2].pos, [10.0, 10.0]);
        let text = DrawCmd::Text {
            font: 0,
            x: 0.0,
            y: 0.0,
            text: "a".into(),
            xscale: 1.0,
            yscale: 1.0,
            angle: 0.0,
            colour: 0,
            alpha: 1.0,
            halign: 0,
            valign: 0,
        };
        b.add(&assets, &ViewMap::IDENTITY, &text);
        assert_eq!(
            b.skipped, 1,
            "text in a font that does not exist is counted"
        );
    }

    fn font() -> Font {
        use pocketale_gmdata::graphics::Glyph;
        // Two glyphs of 2x3 in the item image, at (1, 1) and (3, 1), each
        // moving the pen 3 to the right.
        let g = |ch: u8, x: u16| Glyph {
            ch: ch as u16,
            x,
            y: 1,
            w: 2,
            h: 3,
            shift: 3,
            offset: 0,
        };
        Font {
            name: "f".into(),
            page_item: Some(500),
            scale: [1.0, 1.0],
            glyphs: vec![g(b'a', 1), g(b'b', 3)],
        }
    }

    fn text_cmd(s: &str, halign: u8) -> DrawCmd {
        DrawCmd::Text {
            font: 0,
            x: 10.0,
            y: 20.0,
            text: s.into(),
            xscale: 1.0,
            yscale: 1.0,
            angle: 0.0,
            colour: 0xFF_FFFF,
            alpha: 1.0,
            halign,
            valign: 0,
        }
    }

    #[test]
    fn text_places_each_glyph_after_the_one_before() {
        let g = graphics();
        let fonts = [font()];
        let assets = Assets::new(&g, &[], &[], &fonts);
        let mut b = Builder::default();
        b.add(&assets, &ViewMap::IDENTITY, &text_cmd("ab#a", 0));
        let v = &b.batches[0].vertices;
        assert_eq!(v.len(), 18, "three glyphs, six vertices each");
        assert_eq!(v[0].pos, [10.0, 20.0]);
        assert_eq!(v[6].pos, [13.0, 20.0], "the pen moves 3 to the right");
        assert_eq!(v[12].pos, [10.0, 23.0], "the hash starts a line 3 lower");
        assert_eq!(b.skipped, 0);
    }

    #[test]
    fn centred_text_starts_half_its_width_to_the_left() {
        let g = graphics();
        let fonts = [font()];
        let assets = Assets::new(&g, &[], &[], &fonts);
        let mut b = Builder::default();
        b.add(&assets, &ViewMap::IDENTITY, &text_cmd("ab", 1));
        assert_eq!(b.batches[0].vertices[0].pos, [7.0, 20.0]);
    }
}
