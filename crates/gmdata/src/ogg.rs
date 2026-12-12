//! Reads the length of an Ogg Vorbis file without decoding it.
//!
//! An Ogg file is a list of pages. A page header: `OggS`, `u8` version,
//! `u8` type, `i64` granule position, `u32` serial, `u32` sequence, `u32`
//! CRC, `u8` segment count, then the segment table. The page data follows.
//! The first page holds the Vorbis identification header, with the channel
//! count and the sample rate. The granule position of the last page is the
//! number of samples in the stream.

/// The facts about an Ogg Vorbis file that the analyzer needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OggInfo {
    pub sample_rate: u32,
    pub channels: u8,
    /// The number of samples for each channel.
    pub samples: u64,
}

impl OggInfo {
    /// The length in seconds.
    pub fn seconds(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.samples as f64 / self.sample_rate as f64
        }
    }
}

struct Page<'a> {
    granule: i64,
    data: &'a [u8],
    next: usize,
}

fn page_at(data: &[u8], at: usize) -> Option<Page<'_>> {
    let header = data.get(at..at.checked_add(27)?)?;
    if &header[0..4] != b"OggS" {
        return None;
    }
    let granule = i64::from_le_bytes(header[6..14].try_into().ok()?);
    let segments = header[26] as usize;
    let table = data.get(at + 27..at + 27 + segments)?;
    let body_len: usize = table.iter().map(|&b| b as usize).sum();
    let body_at = at + 27 + segments;
    let body = data.get(body_at..body_at + body_len)?;
    Some(Page {
        granule,
        data: body,
        next: body_at + body_len,
    })
}

/// Returns the facts about the Ogg Vorbis file in `data`, or `None` if the
/// data is not a complete Ogg Vorbis stream.
pub fn ogg_info(data: &[u8]) -> Option<OggInfo> {
    let first = page_at(data, 0)?;
    // The identification header: 0x01, "vorbis", u32 version, u8 channels,
    // u32 sample rate.
    let id = first.data;
    if id.len() < 16 || id[0] != 1 || &id[1..7] != b"vorbis" {
        return None;
    }
    let channels = id[11];
    let sample_rate = u32::from_le_bytes(id[12..16].try_into().ok()?);

    let mut last_granule = first.granule;
    let mut at = first.next;
    while at < data.len() {
        let page = page_at(data, at)?;
        // A granule of -1 marks a page on which no packet ends.
        if page.granule >= 0 {
            last_granule = page.granule;
        }
        at = page.next;
    }
    Some(OggInfo {
        sample_rate,
        channels,
        samples: last_granule.max(0) as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(granule: i64, body: &[u8]) -> Vec<u8> {
        assert!(body.len() < 255);
        let mut p = b"OggS".to_vec();
        p.push(0);
        p.push(0);
        p.extend_from_slice(&granule.to_le_bytes());
        p.extend_from_slice(&[0; 12]); // serial, sequence, CRC
        p.push(1);
        p.push(body.len() as u8);
        p.extend_from_slice(body);
        p
    }

    fn id_header(channels: u8, rate: u32) -> Vec<u8> {
        let mut h = vec![1];
        h.extend_from_slice(b"vorbis");
        h.extend_from_slice(&0u32.to_le_bytes());
        h.push(channels);
        h.extend_from_slice(&rate.to_le_bytes());
        h.extend_from_slice(&[0; 14]);
        h
    }

    #[test]
    fn reads_rate_channels_and_length() {
        let mut file = page(0, &id_header(2, 44100));
        file.extend(page(-1, &[0; 40]));
        file.extend(page(88200, &[0; 40]));
        let info = ogg_info(&file).unwrap();
        assert_eq!(
            info,
            OggInfo {
                sample_rate: 44100,
                channels: 2,
                samples: 88200
            }
        );
        assert_eq!(info.seconds(), 2.0);
    }

    #[test]
    fn not_ogg_gives_none() {
        assert_eq!(ogg_info(b"RIFF....WAVEfmt "), None);
        assert_eq!(ogg_info(&[]), None);
    }

    #[test]
    fn cut_file_gives_none() {
        let mut file = page(0, &id_header(1, 32000));
        file.extend(page(32000, &[0; 40]));
        file.truncate(file.len() - 5);
        assert_eq!(ogg_info(&file), None);
    }
}
