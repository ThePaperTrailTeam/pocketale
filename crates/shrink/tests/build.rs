//! Builds game.utp from a synthetic game.

// A failed unwrap in a test is a failed test.
#![allow(clippy::unwrap_used)]

use pocketale_gmdata::writer::FormWriter;
use pocketale_pack::{Kind, Pack};

fn png_2x1() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, 2, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[255, 0, 0, 255, 0, 255, 0, 255])
            .unwrap();
    }
    out
}

fn game() -> Vec<u8> {
    let mut w = FormWriter::new();
    w.begin_chunk(b"STRG");
    w.u32(0);
    w.string("hello");
    w.end_chunk();
    w.begin_chunk(b"TXTR");
    let slots = w.ptr_list(1);
    let at = w.pos();
    w.patch(slots[0], at);
    w.u32(0);
    let s = w.slot();
    let p = w.pos();
    w.bytes(&png_2x1());
    w.patch(s, p);
    w.end_chunk();
    w.begin_chunk(b"TPAG");
    let slots = w.ptr_list(2);
    for (slot, x) in slots.iter().zip([0u16, 1]) {
        let at = w.pos();
        w.patch(*slot, at);
        for v in [x, 0, 1, 1, 0, 0, 1, 1, 1, 1] {
            w.u16(v);
        }
        w.u16(0);
        w.u16(0);
    }
    w.end_chunk();
    w.begin_chunk(b"OPTN");
    w.u32(1);
    w.end_chunk();
    w.finish()
}

#[test]
fn builds_a_file_that_the_reader_accepts() {
    let data = game();
    let (file, report) = pocketale_shrink::build(&data, &[]).unwrap();
    assert_eq!(report.total, file.len() as u64);
    let pack = Pack::parse(&file).unwrap();
    let gfx = pocketale_shrink::graphics::Graphics::decode(
        &pack.section(Kind::GRAPHICS).unwrap().unwrap(),
    )
    .unwrap();
    assert_eq!(gfx.items.len(), 2);
    // The red and the green pixel come back exactly.
    let red = gfx.items[0];
    let green = gfx.items[1];
    assert_eq!(
        gfx.atlases[red.atlas as usize].pixel(red.x as usize, red.y as usize),
        [255, 0, 0, 255]
    );
    assert_eq!(
        gfx.atlases[green.atlas as usize].pixel(green.x as usize, green.y as usize),
        [0, 255, 0, 255]
    );
    let meta =
        pocketale_shrink::chunks::decode(&pack.section(Kind::META).unwrap().unwrap()).unwrap();
    assert_eq!(meta.iter().map(|m| m.0).collect::<Vec<_>>(), [*b"OPTN"]);
    assert!(report.to_string().contains("total"));
}
