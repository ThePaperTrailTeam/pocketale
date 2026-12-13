//! The SFX section: the sound effects, as Opus packets.
//!
//! Each sound is mono at [`RATE`] Hz, in frames of [`FRAME`] samples.
//!
//! Layout (all numbers little endian): `u32` count of sounds, then for each
//! sound: `u32` sample count, `u16` pre-skip, `u32` packet count, a `u16`
//! length for each packet, and the bytes of the packets.
//!
//! The decoder drops the first pre-skip samples, then keeps the sample count.

use opus_pure::OpusDecoder;

/// The sample rate of the sounds.
pub const RATE: u32 = 24_000;
/// The samples in one Opus frame: 20 ms.
pub const FRAME: usize = 480;

/// One sound, encoded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Encoded {
    pub samples: u32,
    pub pre_skip: u16,
    pub packets: Vec<Vec<u8>>,
}

impl Encoded {
    /// The length of the sound in seconds.
    pub fn seconds(&self) -> f64 {
        self.samples as f64 / RATE as f64
    }

    /// Decodes the sound to samples from -1 to 1.
    pub fn decode(&self) -> Option<Vec<f32>> {
        let mut dec = OpusDecoder::new(RATE as i32, 1).ok()?;
        let mut out = Vec::with_capacity(self.packets.len() * FRAME);
        let mut frame = [0f32; FRAME];
        for p in &self.packets {
            let n = dec.decode(p, FRAME, &mut frame).ok()?;
            out.extend_from_slice(&frame[..n]);
        }
        let start = (self.pre_skip as usize).min(out.len());
        let end = (start + self.samples as usize).min(out.len());
        Some(out[start..end].to_vec())
    }
}

/// Writes the section.
pub fn encode_section(sounds: &[Encoded]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(sounds.len() as u32).to_le_bytes());
    for s in sounds {
        out.extend_from_slice(&s.samples.to_le_bytes());
        out.extend_from_slice(&s.pre_skip.to_le_bytes());
        out.extend_from_slice(&(s.packets.len() as u32).to_le_bytes());
        for p in &s.packets {
            out.extend_from_slice(&(p.len() as u16).to_le_bytes());
        }
        for p in &s.packets {
            out.extend_from_slice(p);
        }
    }
    out
}

/// Reads the section. Returns `None` if the bytes are damaged.
pub fn decode_section(d: &[u8]) -> Option<Vec<Encoded>> {
    let u32_at = |at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
    let u16_at = |at: usize| Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?));
    let count = u32_at(0)? as usize;
    let mut at = 4;
    let mut out = Vec::with_capacity(count.min(d.len()));
    for _ in 0..count {
        let samples = u32_at(at)?;
        let pre_skip = u16_at(at + 4)?;
        let n = u32_at(at + 6)? as usize;
        at += 10;
        let mut lens = Vec::with_capacity(n.min(d.len()));
        for i in 0..n {
            lens.push(u16_at(at + 2 * i)? as usize);
        }
        at += 2 * n;
        let mut packets = Vec::with_capacity(n);
        for len in lens {
            packets.push(d.get(at..at + len)?.to_vec());
            at += len;
        }
        out.push(Encoded {
            samples,
            pre_skip,
            packets,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_round_trip() {
        let sounds = vec![
            Encoded {
                samples: 7,
                pre_skip: 3,
                packets: vec![vec![1, 2, 3], vec![], vec![9]],
            },
            Encoded::default(),
        ];
        let bytes = encode_section(&sounds);
        assert_eq!(decode_section(&bytes), Some(sounds));
    }

    #[test]
    fn damaged_section_is_refused() {
        let sounds = vec![Encoded {
            samples: 1,
            pre_skip: 0,
            packets: vec![vec![5; 10]],
        }];
        let bytes = encode_section(&sounds);
        assert_eq!(decode_section(&bytes[..bytes.len() - 1]), None);
    }

    #[test]
    fn seconds_uses_the_rate() {
        let s = Encoded {
            samples: RATE * 3 / 2,
            ..Default::default()
        };
        assert!((s.seconds() - 1.5).abs() < 1e-9);
    }
}
