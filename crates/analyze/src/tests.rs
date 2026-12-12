//! Tests on a synthetic game that each test builds. No test reads a game
//! file.

use pocketale_gmdata::writer::FormWriter;

use super::*;

const BUDGET: Budget = Budget {
    music: 4_194_304,
    min_bitrate: 12_000,
};

/// A 4x2 RGBA image. The left and right 2x2 squares have the same pixels.
fn png_4x2() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, 4, 2);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let row1 = [red, blue, red, blue].concat();
        let row2 = [blue, red, blue, red].concat();
        w.write_image_data(&[row1, row2].concat()).unwrap();
    }
    out
}

/// A data.win with one texture page, three page items, one sprite, two
/// sounds and three audio entries. Audio 0 and audio 2 have the same bytes.
/// No sound uses audio 2. Page items 0 and 1 have the same pixels. No asset
/// uses page item 2.
fn game_file() -> (Vec<u8>, Vec<u32>) {
    let mut w = FormWriter::new();
    w.begin_chunk(b"STRG");
    w.u32(0);
    let spr = w.string("spr_test");
    let snd_a = w.string("snd_a");
    let snd_b = w.string("snd_b");
    w.end_chunk();

    w.begin_chunk(b"TXTR");
    let slots = w.ptr_list(1);
    let at = w.pos();
    w.patch(slots[0], at);
    w.u32(0);
    let png_slot = w.slot();
    let png_at = w.pos();
    w.bytes(&png_4x2());
    w.patch(png_slot, png_at);
    w.end_chunk();

    w.begin_chunk(b"TPAG");
    let slots = w.ptr_list(3);
    let mut items = Vec::new();
    for (slot, (x, iw)) in slots.iter().zip([(0u16, 2u16), (2, 2), (0, 4)]) {
        let at = w.pos();
        w.patch(*slot, at);
        items.push(at);
        for v in [x, 0, iw, 2, 0, 0, iw, 2, iw, 2] {
            w.u16(v);
        }
        w.u16(0);
        w.u16(0);
    }
    w.end_chunk();

    w.begin_chunk(b"SPRT");
    let slots = w.ptr_list(1);
    let at = w.pos();
    w.patch(slots[0], at);
    w.u32(spr);
    w.u32(2);
    w.u32(2);
    for _ in 0..11 {
        w.u32(0);
    }
    w.u32(2);
    w.u32(items[0]);
    w.u32(items[1]);
    w.u32(0);
    w.end_chunk();

    w.begin_chunk(b"SOND");
    let slots = w.ptr_list(2);
    for (slot, (name, audio)) in slots.iter().zip([(snd_a, 0i32), (snd_b, 1)]) {
        let at = w.pos();
        w.patch(*slot, at);
        w.u32(name);
        w.u32(0x64);
        w.u32(0);
        w.u32(0);
        w.u32(0);
        w.f32(1.0);
        w.f32(1.0);
        w.i32(0);
        w.i32(audio);
    }
    w.end_chunk();

    w.begin_chunk(b"AUDO");
    let slots = w.ptr_list(3);
    for (slot, bytes) in slots.iter().zip([&b"same"[..], b"diff", b"same"]) {
        let at = w.pos();
        w.patch(*slot, at);
        w.u32(bytes.len() as u32);
        w.bytes(bytes);
    }
    w.end_chunk();

    w.begin_chunk(b"ZZZZ");
    w.bytes(&[0; 10]);
    w.end_chunk();
    (w.finish(), items)
}

/// An Ogg Vorbis stream with a length of `seconds` at 44100 Hz. Only the
/// headers that the reader uses are real.
fn ogg(seconds: u64) -> Vec<u8> {
    let page = |granule: i64, body: &[u8]| {
        let mut p = b"OggS".to_vec();
        p.extend_from_slice(&[0, 0]);
        p.extend_from_slice(&granule.to_le_bytes());
        p.extend_from_slice(&[0; 12]);
        p.push(1);
        p.push(body.len() as u8);
        p.extend_from_slice(body);
        p
    };
    let mut id = vec![1];
    id.extend_from_slice(b"vorbis");
    id.extend_from_slice(&[0; 4]);
    id.push(1);
    id.extend_from_slice(&44100u32.to_le_bytes());
    id.extend_from_slice(&[0; 14]);
    let mut f = page(0, &id);
    f.extend(page((seconds * 44100) as i64, &[0; 20]));
    f
}

fn music() -> Vec<(String, Vec<u8>)> {
    vec![
        ("mus_a.ogg".into(), ogg(60)),
        ("mus_copy.ogg".into(), ogg(60)),
        ("notes.wav".into(), b"RIFF".to_vec()),
    ]
}

#[test]
fn categories_sum_to_input_size() {
    let (data, _) = game_file();
    let report = analyze(&data, &music(), BUDGET).unwrap();
    let sum: u64 = report.categories.iter().map(|(_, n)| n).sum();
    assert_eq!(sum, report.input_size);
    let music_bytes: u64 = music().iter().map(|(_, b)| b.len() as u64).sum();
    assert_eq!(report.input_size, data.len() as u64 + music_bytes);
    let other = report
        .categories
        .iter()
        .find(|(c, _)| *c == Category::Other)
        .unwrap()
        .1;
    // The FORM header, 7 chunk headers, the 10 bytes of the unknown chunk,
    // and the SOND chunk, which holds metadata for sound effects and music.
    let form = pocketale_gmdata::Form::parse(&data).unwrap();
    let sond = form.chunk(b"SOND").unwrap().len as u64;
    assert_eq!(other, 8 + 7 * 8 + 10 + sond);
}

#[test]
fn finds_duplicate_audio_and_music() {
    let (data, _) = game_file();
    let report = analyze(&data, &music(), BUDGET).unwrap();
    assert_eq!(
        report.dup_audio,
        [vec!["snd_a".to_string(), "audio 2".to_string()]]
    );
    assert_eq!(
        report.dup_music,
        [vec!["mus_a.ogg".to_string(), "mus_copy.ogg".to_string()]]
    );
}

#[test]
fn finds_duplicate_page_items() {
    let (data, items) = game_file();
    let report = analyze(&data, &[], BUDGET).unwrap();
    assert_eq!(
        report.dup_page_items,
        [vec![items[0] as usize, items[1] as usize]]
    );
}

#[test]
fn finds_assets_with_no_reference() {
    let (data, items) = game_file();
    let report = analyze(&data, &[], BUDGET).unwrap();
    assert_eq!(report.no_reference.audio, [2]);
    assert_eq!(report.no_reference.page_items, [items[2] as usize]);
    assert!(report.no_reference.textures.is_empty());
}

#[test]
fn music_length_sets_the_bitrate() {
    let (data, _) = game_file();
    let report = analyze(&data, &music(), BUDGET).unwrap();
    assert_eq!(report.music.tracks, 2);
    assert_eq!(report.music.seconds, 120.0);
    assert_eq!(
        report.music.fitting_bitrate,
        (4_194_304.0 * 8.0 / 120.0) as u32
    );
    assert_eq!(report.music.other_audio, [("notes.wav".to_string(), 4)]);
}

#[test]
fn low_bitrate_prints_a_warning() {
    let (data, _) = game_file();
    let long = vec![("long.ogg".to_string(), ogg(10_000))];
    let report = analyze(&data, &long, BUDGET).unwrap();
    assert!(report.music.fitting_bitrate < 12_000);
    assert!(report.to_string().contains("WARNING"));
}

#[test]
fn damaged_file_is_an_error_and_not_a_panic() {
    let (mut data, _) = game_file();
    data.truncate(data.len() / 2);
    assert!(analyze(&data, &[], BUDGET).is_err());
    let (mut data, _) = game_file();
    for b in data.iter_mut().skip(8).step_by(7) {
        *b ^= 0x5a;
    }
    // Damage in many places: any result is fine, but no panic.
    let _ = analyze(&data, &[], BUDGET);
}

#[test]
fn report_lists_the_largest_assets_first() {
    let (data, _) = game_file();
    let report = analyze(&data, &music(), BUDGET).unwrap();
    let sizes: Vec<u64> = report.largest.iter().map(|a| a.size).collect();
    let mut sorted = sizes.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(sizes, sorted);
    let text = report.to_string();
    assert!(text.contains("size of each category"));
    assert!(text.contains("spr") || text.contains("page 0"));
}

#[test]
fn report_prints_the_exact_bytes_of_each_category() {
    let (data, _) = game_file();
    let report = analyze(&data, &music(), BUDGET).unwrap();
    let text = report.to_string();
    for (c, n) in &report.categories {
        // The padded label, so that "text" does not match "textures".
        let label = format!("{:<22}", c.label());
        let line = text
            .lines()
            .find(|l| l.trim_start().starts_with(&label))
            .unwrap();
        assert!(line.contains(&format!(" {n} B")), "{line}");
    }
}
