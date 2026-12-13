//! The graphics section: each unique image in an atlas with a palette.
//!
//! The shrinker cuts each page item out of its texture page. Items with the
//! same pixels share one rectangle. Shelf packing puts the images into
//! atlases of at most `MAX_SIZE` by `MAX_SIZE` pixels. Each atlas has its own
//! palette of at most 256 colours, and a depth of 1, 2, 4 or 8 bits for each
//! pixel. An image with more than 256 colours goes alone into an atlas of
//! 32 bits for each pixel.
//!
//! A pixel with an alpha of zero becomes (0, 0, 0, 0). The colour of such a
//! pixel never shows, and this keeps the palettes small.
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

use std::collections::{BTreeMap, HashMap};

use pocketale_analyze::dupes::{self, Hash, Rgba};
use pocketale_gmdata::Game;

pub const MAX_SIZE: u16 = 2048;

/// An image cut from a texture page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u16,
    pub height: u16,
    /// RGBA bytes, row by row.
    pub pixels: Vec<u8>,
}

impl Image {
    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.width as usize + x) * 4;
        let p = [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ];
        if p[3] == 0 { [0; 4] } else { p }
    }

    fn colours(&self) -> Vec<[u8; 4]> {
        let mut set: Vec<[u8; 4]> = (0..self.height as usize)
            .flat_map(|y| (0..self.width as usize).map(move |x| (x, y)))
            .map(|(x, y)| self.pixel(x, y))
            .collect();
        set.sort_unstable();
        set.dedup();
        set
    }
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The page item at this offset is not inside its texture page.
    ItemOutsidePage(usize),
    /// The texture page with this index does not decode.
    BadPage(usize),
    /// An image is larger than an atlas.
    TooLarge { width: u16, height: u16 },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::ItemOutsidePage(o) => write!(f, "the page item at byte {o} is outside its page"),
            Error::BadPage(i) => write!(f, "the texture page {i} does not decode"),
            Error::TooLarge { width, height } => {
                write!(f, "an image of {width}x{height} is larger than an atlas")
            }
        }
    }
}

impl std::error::Error for Error {}

fn bits_for(colours: usize) -> u8 {
    match colours {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    }
}

/// A shelf packer for one atlas.
struct Shelves {
    shelves: Vec<(u16, u16, u16)>, // y, height, next x
    bottom: u16,
    width: u16,
}

impl Shelves {
    fn new() -> Self {
        Shelves {
            shelves: Vec::new(),
            bottom: 0,
            width: 0,
        }
    }

    /// Finds a place for a w x h image, or `None` if the atlas is full.
    fn place(&mut self, w: u16, h: u16) -> Option<(u16, u16)> {
        let best = self
            .shelves
            .iter_mut()
            .filter(|s| s.1 >= h && MAX_SIZE - s.2 >= w)
            .min_by_key(|s| s.1 - h);
        if let Some(s) = best {
            let at = (s.2, s.0);
            s.2 += w;
            self.width = self.width.max(s.2);
            return Some(at);
        }
        if MAX_SIZE - self.bottom >= h {
            let y = self.bottom;
            self.shelves.push((y, h, w));
            self.bottom += h;
            self.width = self.width.max(w);
            return Some((0, y));
        }
        None
    }
}

struct Open {
    shelves: Shelves,
    palette: BTreeMap<[u8; 4], ()>,
    placed: Vec<(usize, u16, u16)>, // image index, x, y
}

/// Where an image went: the atlas index, then x and y in the atlas.
pub type Placed = (u16, u16, u16);

/// Packs unique images into atlases. Returns the atlases and, for each
/// image, its atlas and position.
pub fn pack_images(images: &[Image]) -> Result<(Vec<Atlas>, Vec<Placed>), Error> {
    for img in images {
        if img.width > MAX_SIZE || img.height > MAX_SIZE {
            return Err(Error::TooLarge {
                width: img.width,
                height: img.height,
            });
        }
    }
    // Tall images first gives fuller shelves.
    let mut order: Vec<usize> = (0..images.len()).collect();
    order.sort_by_key(|&i| {
        (
            std::cmp::Reverse(images[i].height),
            std::cmp::Reverse(images[i].width),
            i,
        )
    });

    let mut finished: Vec<Open> = Vec::new();
    let mut direct: Vec<usize> = Vec::new();
    let mut open = Open {
        shelves: Shelves::new(),
        palette: BTreeMap::new(),
        placed: Vec::new(),
    };
    for i in order {
        let img = &images[i];
        let colours = img.colours();
        if colours.len() > 256 {
            direct.push(i);
            continue;
        }
        let new_colours = colours
            .iter()
            .filter(|c| !open.palette.contains_key(*c))
            .count();
        let fits_palette = open.palette.len() + new_colours <= 256;
        let spot = if fits_palette {
            open.shelves.place(img.width, img.height)
        } else {
            None
        };
        let (x, y) = match spot {
            Some(p) => p,
            None => {
                let full = std::mem::replace(
                    &mut open,
                    Open {
                        shelves: Shelves::new(),
                        palette: BTreeMap::new(),
                        placed: Vec::new(),
                    },
                );
                finished.push(full);
                open.shelves
                    .place(img.width, img.height)
                    .ok_or(Error::TooLarge {
                        width: img.width,
                        height: img.height,
                    })?
            }
        };
        for c in colours {
            open.palette.insert(c, ());
        }
        open.placed.push((i, x, y));
    }
    if !open.placed.is_empty() {
        finished.push(open);
    }

    let mut where_: Vec<Placed> = vec![(0, 0, 0); images.len()];
    let mut atlases = Vec::new();
    for o in finished {
        let palette: Vec<[u8; 4]> = o.palette.keys().copied().collect();
        let index: HashMap<[u8; 4], u8> = palette
            .iter()
            .enumerate()
            .map(|(i, c)| (*c, i as u8))
            .collect();
        let (w, h) = (o.shelves.width, o.shelves.bottom);
        let bits = bits_for(palette.len());
        let mut grid = vec![0u8; w as usize * h as usize];
        for &(i, x, y) in &o.placed {
            let img = &images[i];
            for yy in 0..img.height as usize {
                for xx in 0..img.width as usize {
                    let at = (y as usize + yy) * w as usize + x as usize + xx;
                    grid[at] = index[&img.pixel(xx, yy)];
                }
            }
            where_[i] = (atlases.len() as u16, x, y);
        }
        atlases.push(Atlas {
            width: w,
            height: h,
            bits,
            palette,
            data: pack_bits(&grid, w, h, bits),
        });
    }
    for i in direct {
        let img = &images[i];
        let mut data = Vec::with_capacity(img.pixels.len());
        for y in 0..img.height as usize {
            for x in 0..img.width as usize {
                data.extend_from_slice(&img.pixel(x, y));
            }
        }
        where_[i] = (atlases.len() as u16, 0, 0);
        atlases.push(Atlas {
            width: img.width,
            height: img.height,
            bits: 32,
            palette: Vec::new(),
            data,
        });
    }
    Ok((atlases, where_))
}

/// Packs indexes of `bits` bits, most significant first, each row starting
/// on a byte boundary.
fn pack_bits(grid: &[u8], w: u16, h: u16, bits: u8) -> Vec<u8> {
    let per_byte = 8 / bits as usize;
    let row_bytes = (w as usize).div_ceil(per_byte);
    let mut out = vec![0u8; row_bytes * h as usize];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let v = grid[y * w as usize + x];
            let byte = y * row_bytes + x / per_byte;
            let shift = 8 - bits as usize * (x % per_byte + 1);
            out[byte] |= v << shift;
        }
    }
    out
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

/// Builds the graphics of a game.
pub fn build(game: &Game, data: &[u8]) -> Result<Graphics, Error> {
    let pages: Vec<Rgba> = game
        .textures
        .iter()
        .enumerate()
        .map(|(i, t)| {
            dupes::decode_png(&data[t.offset..t.offset + t.png_len]).ok_or(Error::BadPage(i))
        })
        .collect::<Result<_, _>>()?;

    let mut images: Vec<Image> = Vec::new();
    let mut by_hash: HashMap<Hash, usize> = HashMap::new();
    let mut item_image: Vec<(usize, usize)> = Vec::new(); // page item index, image index
    for (n, p) in game.page_items.iter().enumerate() {
        let page = usize::try_from(p.texture)
            .ok()
            .and_then(|i| pages.get(i))
            .ok_or(Error::ItemOutsidePage(p.offset))?;
        let (x, y, w, h) = (
            p.src_x as u32,
            p.src_y as u32,
            p.src_w as u32,
            p.src_h as u32,
        );
        let hash = dupes::hash_region(page, x, y, w, h).ok_or(Error::ItemOutsidePage(p.offset))?;
        let idx = *by_hash.entry(hash).or_insert_with(|| {
            let mut pixels = Vec::with_capacity((w * h * 4) as usize);
            for row in y..y + h {
                let start = ((row * page.width + x) * 4) as usize;
                pixels.extend_from_slice(&page.pixels[start..start + (w * 4) as usize]);
            }
            images.push(Image {
                width: w as u16,
                height: h as u16,
                pixels,
            });
            images.len() - 1
        });
        item_image.push((n, idx));
    }

    let (atlases, where_) = pack_images(&images)?;
    let items = item_image
        .into_iter()
        .map(|(n, idx)| {
            let p = &game.page_items[n];
            let (atlas, x, y) = where_[idx];
            Item {
                page_item: p.offset as u32,
                atlas,
                x,
                y,
                w: images[idx].width,
                h: images[idx].height,
                placement: Placement {
                    target_x: p.target_x,
                    target_y: p.target_y,
                    target_w: p.target_w,
                    target_h: p.target_h,
                    bound_w: p.bound_w,
                    bound_h: p.bound_h,
                },
            }
        })
        .collect();
    Ok(Graphics { atlases, items })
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

    /// An image of w x h where pixel (x, y) has colour f(x, y).
    fn image(w: u16, h: u16, f: impl Fn(usize, usize) -> [u8; 4]) -> Image {
        let mut pixels = Vec::new();
        for y in 0..h as usize {
            for x in 0..w as usize {
                pixels.extend_from_slice(&f(x, y));
            }
        }
        Image {
            width: w,
            height: h,
            pixels,
        }
    }

    fn assert_same(img: &Image, atlas: &Atlas, x: u16, y: u16) {
        for yy in 0..img.height as usize {
            for xx in 0..img.width as usize {
                assert_eq!(
                    atlas.pixel(x as usize + xx, y as usize + yy),
                    img.pixel(xx, yy)
                );
            }
        }
    }

    #[test]
    fn pixels_come_back_exactly() {
        let imgs = vec![
            image(3, 5, |x, y| [x as u8 * 40, y as u8 * 40, 0, 255]),
            image(7, 2, |x, _| {
                if x % 2 == 0 {
                    [255, 255, 255, 255]
                } else {
                    [0, 0, 0, 0]
                }
            }),
            image(1, 1, |_, _| [9, 9, 9, 128]),
        ];
        let (atlases, where_) = pack_images(&imgs).unwrap();
        assert_eq!(atlases.len(), 1);
        for (img, (a, x, y)) in imgs.iter().zip(&where_) {
            assert_same(img, &atlases[*a as usize], *x, *y);
        }
    }

    #[test]
    fn depth_follows_palette_size() {
        let two = vec![image(4, 4, |x, _| {
            if x < 2 {
                [1, 1, 1, 255]
            } else {
                [2, 2, 2, 255]
            }
        })];
        assert_eq!(pack_images(&two).unwrap().0[0].bits, 1);
        let ten = vec![image(10, 1, |x, _| [x as u8, 0, 0, 255])];
        assert_eq!(pack_images(&ten).unwrap().0[0].bits, 4);
    }

    #[test]
    fn transparent_pixels_share_one_colour() {
        let img = image(4, 1, |x, _| [x as u8 * 50, 7, 7, 0]);
        let (atlases, _) = pack_images(&[img]).unwrap();
        assert_eq!(atlases[0].palette, [[0, 0, 0, 0]]);
    }

    #[test]
    fn too_many_colours_split_the_atlas() {
        // Two images of 200 colours each: together more than 256.
        let a = image(200, 1, |x, _| [x as u8, 0, 0, 255]);
        let b = image(200, 1, |x, _| [0, x as u8, 0, 255]);
        let (atlases, where_) = pack_images(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(atlases.len(), 2);
        assert_same(&a, &atlases[where_[0].0 as usize], where_[0].1, where_[0].2);
        assert_same(&b, &atlases[where_[1].0 as usize], where_[1].1, where_[1].2);
    }

    #[test]
    fn image_with_more_than_256_colours_is_stored_direct() {
        let img = image(20, 20, |x, y| [x as u8, y as u8, 3, 255]);
        let (atlases, where_) = pack_images(std::slice::from_ref(&img)).unwrap();
        assert_eq!(atlases[0].bits, 32);
        assert_same(&img, &atlases[0], where_[0].1, where_[0].2);
    }

    #[test]
    fn full_atlas_opens_a_new_one() {
        let big = image(MAX_SIZE, MAX_SIZE / 2 + 1, |_, _| [1, 2, 3, 255]);
        let (atlases, where_) = pack_images(&[big.clone(), big]).unwrap();
        assert_eq!(atlases.len(), 2);
        assert_ne!(where_[0].0, where_[1].0);
    }

    #[test]
    fn too_large_image_is_an_error() {
        let img = Image {
            width: MAX_SIZE + 1,
            height: 1,
            pixels: vec![0; (MAX_SIZE as usize + 1) * 4],
        };
        assert!(matches!(pack_images(&[img]), Err(Error::TooLarge { .. })));
    }

    #[test]
    fn paeth_filter_round_trip() {
        let img = image(9, 7, |x, y| {
            [(x * 31) as u8, (y * 17) as u8, (x * y) as u8, 200]
        });
        let f = paeth_filter(&img.pixels, 9);
        assert_ne!(f, img.pixels);
        let mut d = f;
        paeth_unfilter(&mut d, 9);
        assert_eq!(d, img.pixels);
    }

    #[test]
    fn direct_atlas_survives_encode_and_decode() {
        let img = image(20, 20, |x, y| [x as u8, y as u8, 3, 255]);
        let (atlases, _) = pack_images(std::slice::from_ref(&img)).unwrap();
        let g = Graphics {
            atlases,
            items: Vec::new(),
        };
        assert_eq!(Graphics::decode(&g.encode()).unwrap(), g);
    }

    #[test]
    fn encode_and_decode_agree() {
        let imgs = vec![image(3, 3, |x, y| [x as u8, y as u8, 0, 255])];
        let (atlases, where_) = pack_images(&imgs).unwrap();
        let g = Graphics {
            atlases,
            items: vec![Item {
                page_item: 77,
                atlas: where_[0].0,
                x: where_[0].1,
                y: where_[0].2,
                w: 3,
                h: 3,
                placement: Placement {
                    target_x: 1,
                    bound_w: 5,
                    ..Default::default()
                },
            }],
        };
        let bytes = g.encode();
        assert_eq!(Graphics::decode(&bytes).unwrap(), g);
        assert_eq!(Graphics::decode(&bytes[..bytes.len() - 1]), None);
    }
}
