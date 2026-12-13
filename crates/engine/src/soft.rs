//! A renderer on the CPU. It draws the same triangles as the window, so a
//! test or a tool can see a frame with no window and no GPU.

use pocketale_pack::graphics::Graphics;

use crate::quad::{Batch, HEIGHT, WIDTH};

const W: usize = WIDTH as usize;
const H: usize = HEIGHT as usize;

/// A source of texture colours.
pub trait Sampler {
    /// The colour at (u, v) of a texture, from 0 to 1. `None` is the white
    /// texture.
    fn sample(&self, texture: Option<u16>, u: f32, v: f32) -> [f32; 4];
}

/// The atlases as they are: each sample reads the palette of the atlas.
/// This needs no copy of the images.
impl Sampler for Graphics {
    fn sample(&self, texture: Option<u16>, u: f32, v: f32) -> [f32; 4] {
        let Some(a) = texture.and_then(|t| self.atlases.get(t as usize)) else {
            return [1.0; 4];
        };
        let (w, h) = (a.width as usize, a.height as usize);
        if w == 0 || h == 0 {
            return [0.0; 4];
        }
        let x = ((u * w as f32) as usize).min(w - 1);
        let y = ((v * h as f32) as usize).min(h - 1);
        a.pixel(x, y).map(|c| c as f32 / 255.0)
    }
}

/// The textures as RGBA bytes, one for each atlas.
pub struct Textures {
    pages: Vec<(usize, usize, Vec<u8>)>,
}

impl Textures {
    pub fn new(g: &Graphics) -> Textures {
        let pages = g
            .atlases
            .iter()
            .map(|a| {
                let (w, h) = (a.width as usize, a.height as usize);
                let mut px = Vec::with_capacity(w * h * 4);
                for y in 0..h {
                    for x in 0..w {
                        px.extend_from_slice(&a.pixel(x, y));
                    }
                }
                (w, h, px)
            })
            .collect();
        Textures { pages }
    }
}

impl Sampler for Textures {
    fn sample(&self, texture: Option<u16>, u: f32, v: f32) -> [f32; 4] {
        let Some((w, h, px)) = texture.and_then(|t| self.pages.get(t as usize)) else {
            return [1.0; 4];
        };
        let x = ((u * *w as f32) as usize).min(w.saturating_sub(1));
        let y = ((v * *h as f32) as usize).min(h.saturating_sub(1));
        let i = (y * w + x) * 4;
        [
            px[i] as f32 / 255.0,
            px[i + 1] as f32 / 255.0,
            px[i + 2] as f32 / 255.0,
            px[i + 3] as f32 / 255.0,
        ]
    }
}

/// Draws the batches on a black 640x480 image. Returns RGB bytes.
pub fn render(batches: &[Batch], tex: &impl Sampler) -> Vec<u8> {
    let mut img = vec![0f32; W * H * 3];
    for b in batches {
        for &[a, bb, c] in b.vertices.as_chunks::<3>().0 {
            let area = edge(a.pos, bb.pos, c.pos);
            if area.abs() < 1e-9 {
                continue;
            }
            let min_x = a.pos[0].min(bb.pos[0]).min(c.pos[0]).floor().max(0.0) as usize;
            let max_x = a.pos[0].max(bb.pos[0]).max(c.pos[0]).ceil().min(W as f32) as usize;
            let min_y = a.pos[1].min(bb.pos[1]).min(c.pos[1]).floor().max(0.0) as usize;
            let max_y = a.pos[1].max(bb.pos[1]).max(c.pos[1]).ceil().min(H as f32) as usize;
            for y in min_y..max_y {
                for x in min_x..max_x {
                    // The centre of the pixel decides, as on the GPU. A
                    // small offset puts a centre on a shared edge into one
                    // triangle only.
                    let p = [x as f32 + 0.5 + 1e-4, y as f32 + 0.5 + 2e-4];
                    let w0 = edge(bb.pos, c.pos, p) / area;
                    let w1 = edge(c.pos, a.pos, p) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let mix =
                        |f: fn(&crate::quad::Vertex) -> f32| w0 * f(&a) + w1 * f(&bb) + w2 * f(&c);
                    let t = tex.sample(b.texture, mix(|v| v.uv[0]), mix(|v| v.uv[1]));
                    let col = [
                        t[0] * mix(|v| v.colour[0]),
                        t[1] * mix(|v| v.colour[1]),
                        t[2] * mix(|v| v.colour[2]),
                        t[3] * mix(|v| v.colour[3]),
                    ];
                    let i = (y * W + x) * 3;
                    for k in 0..3 {
                        img[i + k] = col[k] * col[3] + img[i + k] * (1.0 - col[3]);
                    }
                }
            }
        }
    }
    img.iter()
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// A screen for `draw_getpixel`: it draws the commands of the frame
/// before on the CPU, one time for each frame, and reads the pixel.
pub fn screen(
    graphics: std::rc::Rc<Graphics>,
    data: &pocketale_runtime::GameData,
) -> pocketale_runtime::game::Screen {
    let (sprites, backgrounds, fonts) = (
        data.sprites.clone(),
        data.backgrounds.clone(),
        data.fonts.clone(),
    );
    let mut cache: Option<(u64, Vec<u8>)> = None;
    Box::new(move |g, x, y| {
        if cache.as_ref().is_none_or(|(f, _)| *f != g.frame) {
            let assets = crate::quad::Assets::new(&graphics, &sprites, &backgrounds, &fonts);
            let view = crate::quad::ViewMap::of_room(&g.state.room);
            let mut b = crate::quad::Builder::default();
            for cmd in &g.last_draw {
                b.add(&assets, &view, cmd);
            }
            cache = Some((g.frame, render(&b.batches, &*graphics)));
        }
        let Some((_, img)) = &cache else {
            return 0;
        };
        if x < 0 || y < 0 || x as usize >= W || y as usize >= H {
            return 0;
        }
        let i = (y as usize * W + x as usize) * 3;
        img[i] as u32 | (img[i + 1] as u32) << 8 | (img[i + 2] as u32) << 16
    })
}

fn edge(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quad::Vertex;

    fn v(x: f32, y: f32, colour: [f32; 4]) -> Vertex {
        Vertex {
            pos: [x, y],
            uv: [0.0, 0.0],
            colour,
        }
    }

    #[test]
    fn a_white_quad_fills_its_pixels_and_alpha_blends() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let half_blue = [0.0, 0.0, 1.0, 0.5];
        let quad = |x0: f32, y0: f32, x1: f32, y1: f32, c| {
            vec![
                v(x0, y0, c),
                v(x1, y0, c),
                v(x1, y1, c),
                v(x0, y0, c),
                v(x1, y1, c),
                v(x0, y1, c),
            ]
        };
        let mut verts = quad(10.0, 10.0, 20.0, 20.0, red);
        verts.extend(quad(15.0, 15.0, 25.0, 25.0, half_blue));
        let batches = [Batch {
            texture: None,
            vertices: verts,
        }];
        let img = render(&batches, &Textures { pages: Vec::new() });
        let px = |x: usize, y: usize| &img[(y * W + x) * 3..(y * W + x) * 3 + 3];
        assert_eq!(px(10, 10), [255, 0, 0]);
        assert_eq!(px(19, 19), [128, 0, 128]);
        assert_eq!(px(24, 24), [0, 0, 128]);
        assert_eq!(px(9, 10), [0, 0, 0]);
        assert_eq!(px(20, 12), [0, 0, 0]);
    }

    #[test]
    fn the_atlases_give_the_same_colours_as_the_rgba_copy() {
        use pocketale_pack::graphics::Atlas;
        let g = Graphics {
            atlases: vec![Atlas {
                width: 2,
                height: 1,
                bits: 1,
                palette: vec![[0, 0, 0, 255], [255, 0, 0, 255]],
                // One bit for each pixel, the first pixel in the high bit:
                // black, then red.
                data: vec![0b0100_0000],
            }],
            items: Vec::new(),
        };
        let copy = Textures::new(&g);
        for u in [0.25, 0.75] {
            assert_eq!(g.sample(Some(0), u, 0.5), copy.sample(Some(0), u, 0.5));
        }
        assert_eq!(g.sample(Some(0), 0.75, 0.5), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(g.sample(None, 0.0, 0.0), [1.0; 4]);
    }

    #[test]
    fn the_screen_reads_the_frame_before_as_gamemaker_colours() {
        use pocketale_runtime::{Game, GameData, draw::DrawCmd};
        let graphics = std::rc::Rc::new(Graphics {
            atlases: Vec::new(),
            items: Vec::new(),
        });
        let data = GameData::default();
        let mut screen = screen(graphics, &data);
        let mut g = Game::new(data);
        // Blue in GameMaker is 0xFF0000.
        g.last_draw = vec![DrawCmd::Rect {
            x1: 10.0,
            y1: 10.0,
            x2: 19.0,
            y2: 19.0,
            colour: 0xFF_0000,
            alpha: 1.0,
            outline: false,
        }];
        assert_eq!(screen(&g, 12, 12), 0xFF_0000);
        assert_eq!(screen(&g, 5, 5), 0);
        assert_eq!(screen(&g, -1, 700), 0);
    }
}
