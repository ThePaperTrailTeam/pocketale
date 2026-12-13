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

/// A mono 8-bit WAV file of silence at 48 kHz.
fn wav_silence(samples: u32) -> Vec<u8> {
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(36 + samples).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    for x in [16u32, 1 | (1 << 16), 48_000, 48_000, 1 | (8 << 16)] {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.extend_from_slice(b"data");
    v.extend_from_slice(&samples.to_le_bytes());
    v.extend(std::iter::repeat_n(128u8, samples as usize));
    v
}

fn game() -> Vec<u8> {
    let mut w = FormWriter::new();
    w.begin_chunk(b"STRG");
    w.u32(0);
    w.string("hello");
    let name = w.string("mus_a");
    let file = w.string("mus_a.ogg");
    w.end_chunk();
    // One sound that streams from the file mus_a.ogg.
    w.begin_chunk(b"SOND");
    let slots = w.ptr_list(1);
    let at = w.pos();
    w.patch(slots[0], at);
    for v in [name, 0x64, 0, file, 0] {
        w.u32(v);
    }
    w.f32(1.0);
    w.f32(1.0);
    w.i32(0);
    w.i32(0);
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
    w.begin_chunk(b"AUDO");
    let slots = w.ptr_list(2);
    for (slot, bytes) in slots.iter().zip([wav_silence(4800), b"not audio".to_vec()]) {
        let at = w.pos();
        w.patch(*slot, at);
        w.u32(bytes.len() as u32);
        w.bytes(&bytes);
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
    let music = vec![("MUS_A.ogg".to_string(), wav_silence(9600))];
    let (file, report) = pocketale_shrink::build(&data, &music).unwrap();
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
    assert_eq!(
        meta.iter().map(|m| m.0).collect::<Vec<_>>(),
        [*b"SOND", *b"OPTN"]
    );
    assert!(report.to_string().contains("total"));
    // The WAV entry becomes 0.1 s at 24 kHz. The entry that does not decode
    // stays as an empty sound, and the report names its bytes.
    let sounds =
        pocketale_pack::sound::decode_section(&pack.section(Kind::SOUND).unwrap().unwrap())
            .unwrap();
    assert_eq!(sounds.len(), 2);
    assert_eq!(sounds[0].samples, 2400);
    assert_eq!(sounds[0].decode().unwrap().len(), 2400);
    assert_eq!(sounds[1].samples, 0);
    assert!(
        report
            .missing
            .contains(&("sound effects that do not decode", 9))
    );
}
