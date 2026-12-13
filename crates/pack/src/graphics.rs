//! The graphics section of game.utp: atlases with a palette for each
//! atlas, and the page items that point into them.
//!
//! Layout of the section (all numbers little endian):
//!
//! - `u16` atlas count, then for each atlas: `u16` width, `u16` height,
//!   `u8` bits for each pixel (1, 2, 4, 8 or 32), `u16` palette length,
//!   the palette as RGBA bytes, `u32` data length, and the data. Each row
//!   of indexes starts on a byte boundary. The data of a 32-bit atlas is
//!   filtered with the Paeth predictor of PNG, for each channel, because
//!   zstd compresses the differences better than the colours.
//! - `u32` item count, then for each item: `u32` page item offset in the
//!   game data file, `u16` atlas, `u16` x, y, width, height, and the
//!   `u16` target x, target y, target width, target height, bounding width,
//!   bounding height of the original page item.

/// The original values of a page item that the engine needs to draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Placement {
    pub target_x: u16,
    pub target_y: u16,
    pub target_w: u16,
    pub target_h: u16,
    pub bound_w: u16,
    pub bound_h: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atlas {
    pub width: u16,
    pub height: u16,
    pub bits: u8,
    pub palette: Vec<[u8; 4]>,
    /// The indexes (or RGBA bytes for 32 bits), packed.
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub page_item: u32,
    pub atlas: u16,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub placement: Placement,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Graphics {
    pub atlases: Vec<Atlas>,
    pub items: Vec<Item>,
}

impl Atlas {
    /// The RGBA colour at (x, y).
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        if self.bits == 32 {
            let i = (y * self.width as usize + x) * 4;
            return [
                self.data[i],
                self.data[i + 1],
                self.data[i + 2],
                self.data[i + 3],
            ];
        }
        let per_byte = 8 / self.bits as usize;
        let row_bytes = (self.width as usize).div_ceil(per_byte);
        let byte = self.data[y * row_bytes + x / per_byte];
        let shift = 8 - self.bits as usize * (x % per_byte + 1);
        let mask = ((1u16 << self.bits) - 1) as u8;
        self.palette[((byte >> shift) & mask) as usize]
    }
}

impl Graphics {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.atlases.len() as u16).to_le_bytes());
        for a in &self.atlases {
            out.extend_from_slice(&a.width.to_le_bytes());
            out.extend_from_slice(&a.height.to_le_bytes());
            out.push(a.bits);
            out.extend_from_slice(&(a.palette.len() as u16).to_le_bytes());
            for c in &a.palette {
                out.extend_from_slice(c);
            }
            let data = if a.bits == 32 {
                paeth_filter(&a.data, a.width as usize)
            } else {
                a.data.clone()
            };
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&data);
        }
        out.extend_from_slice(&(self.items.len() as u32).to_le_bytes());
        for it in &self.items {
            out.extend_from_slice(&it.page_item.to_le_bytes());
            let p = it.placement;
            for v in [
                it.atlas, it.x, it.y, it.w, it.h, p.target_x, p.target_y, p.target_w, p.target_h,
                p.bound_w, p.bound_h,
            ] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }

    /// Reads a section that `encode` wrote. Returns `None` if it is damaged.
    pub fn decode(d: &[u8]) -> Option<Graphics> {
        let mut at = 0usize;
        let mut take = |n: usize| -> Option<&[u8]> {
            let s = d.get(at..at + n)?;
            at += n;
            Some(s)
        };
        let u16_ = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
        let n_atlas = u16_(take(2)?);
        let mut atlases = Vec::new();
        for _ in 0..n_atlas {
            let width = u16_(take(2)?);
            let height = u16_(take(2)?);
            let bits = take(1)?[0];
            let n_pal = u16_(take(2)?) as usize;
            let palette = take(n_pal * 4)?
                .chunks(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect();
            let len = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let mut data = take(len)?.to_vec();
            if bits == 32 {
                if data.len() != width as usize * height as usize * 4 {
                    return None;
                }
                paeth_unfilter(&mut data, width as usize);
            }
            atlases.push(Atlas {
                width,
                height,
                bits,
                palette,
                data,
            });
        }
        let n_items = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let mut items = Vec::new();
        for _ in 0..n_items {
            let page_item = u32::from_le_bytes(take(4)?.try_into().ok()?);
            let mut v = [0u16; 11];
            for slot in &mut v {
                *slot = u16_(take(2)?);
            }
            items.push(Item {
                page_item,
                atlas: v[0],
                x: v[1],
                y: v[2],
                w: v[3],
                h: v[4],
                placement: Placement {
                    target_x: v[5],
                    target_y: v[6],
                    target_w: v[7],
                    target_h: v[8],
                    bound_w: v[9],
                    bound_h: v[10],
                },
            });
        }
        Some(Graphics { atlases, items })
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a16, b16, c16) = (a as i16, b as i16, c as i16);
    let p = a16 + b16 - c16;
    let (pa, pb, pc) = ((p - a16).abs(), (p - b16).abs(), (p - c16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// The neighbours of byte `i` of an RGBA image of width `w`: left, up and
/// up-left, in the same channel. A neighbour outside the image is zero.
fn neighbours(d: &[u8], w: usize, i: usize) -> (u8, u8, u8) {
    let row = w * 4;
    let x = (i % row) / 4;
    let left = if x > 0 { d[i - 4] } else { 0 };
    let up = if i >= row { d[i - row] } else { 0 };
    let up_left = if x > 0 && i >= row { d[i - row - 4] } else { 0 };
    (left, up, up_left)
}

fn paeth_filter(d: &[u8], w: usize) -> Vec<u8> {
    (0..d.len())
        .map(|i| {
            let (a, b, c) = neighbours(d, w, i);
            d[i].wrapping_sub(paeth(a, b, c))
        })
        .collect()
}

fn paeth_unfilter(d: &mut [u8], w: usize) {
    for i in 0..d.len() {
        let (a, b, c) = neighbours(d, w, i);
        d[i] = d[i].wrapping_add(paeth(a, b, c));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paeth_filter_round_trip() {
        let mut pixels = Vec::new();
        for y in 0..7u32 {
            for x in 0..9u32 {
                pixels.extend_from_slice(&[(x * 31) as u8, (y * 17) as u8, (x * y) as u8, 200]);
            }
        }
        let f = paeth_filter(&pixels, 9);
        assert_ne!(f, pixels);
        let mut d = f;
        paeth_unfilter(&mut d, 9);
        assert_eq!(d, pixels);
    }
}
