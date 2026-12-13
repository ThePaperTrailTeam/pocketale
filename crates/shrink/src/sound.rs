//! Sound effects: decodes the WAV and Ogg Vorbis entries of AUDO, and
//! encodes each one as mono Opus at [`sound::RATE`] Hz.

use std::io::Cursor;

use opus_pure::{Application, MAX_PACKET_BYTES, OpusEncoder};
use pocketale_pack::sound::{self, Encoded, FRAME, RATE};

/// The bitrate of the sound effects, in bits per second.
pub const BITRATE: i32 = 24_000;

/// Decoded audio: samples from -1 to 1, interleaved.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: usize,
    pub samples: Vec<f32>,
}

impl Pcm {
    /// Mixes the channels to one.
    pub fn mono(&self) -> Vec<f32> {
        let ch = self.channels.max(1);
        self.samples
            .chunks(ch)
            .map(|c| c.iter().sum::<f32>() / ch as f32)
            .collect()
    }
}

/// Decodes a WAV (PCM, 8 or 16 bit) or an Ogg Vorbis file.
pub fn decode(bytes: &[u8]) -> Option<Pcm> {
    if bytes.starts_with(b"RIFF") {
        decode_wav(bytes)
    } else if bytes.starts_with(b"OggS") {
        decode_vorbis(bytes)
    } else {
        None
    }
}

fn decode_wav(d: &[u8]) -> Option<Pcm> {
    if d.get(8..12)? != b"WAVE" {
        return None;
    }
    let u16_at = |at: usize| Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
    let mut at = 12;
    let mut format = None;
    while at + 8 <= d.len() {
        let id = d.get(at..at + 4)?;
        let len = u32_at(at + 4)? as usize;
        let body = at + 8;
        if id == b"fmt " {
            // Format 1 is integer PCM.
            if u16_at(body)? != 1 {
                return None;
            }
            format = Some((
                u16_at(body + 2)? as usize,
                u32_at(body + 4)?,
                u16_at(body + 14)?,
            ));
        } else if id == b"data" {
            let (channels, rate, bits) = format?;
            let end = (body + len).min(d.len());
            let raw = d.get(body..end)?;
            let samples = match bits {
                8 => raw.iter().map(|&b| (b as f32 - 128.0) / 128.0).collect(),
                16 => raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| i16::from_le_bytes(*c) as f32 / 32768.0)
                    .collect(),
                _ => return None,
            };
            return Some(Pcm {
                rate,
                channels,
                samples,
            });
        }
        // Chunks have an even length.
        at = body + len + (len & 1);
    }
    None
}

fn decode_vorbis(d: &[u8]) -> Option<Pcm> {
    let mut r = lewton::inside_ogg::OggStreamReader::new(Cursor::new(d)).ok()?;
    let channels = r.ident_hdr.audio_channels as usize;
    let rate = r.ident_hdr.audio_sample_rate;
    let mut samples = Vec::new();
    while let Some(p) = r.read_dec_packet_itl().ok()? {
        samples.extend(p.iter().map(|&s| s as f32 / 32768.0));
    }
    Some(Pcm {
        rate,
        channels,
        samples,
    })
}

/// Changes the sample rate with a windowed sinc filter.
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || x.is_empty() {
        return x.to_vec();
    }
    const HALF: i64 = 16;
    let ratio = from as f64 / to as f64;
    let cut = (to as f64 / from as f64).min(1.0) * 0.95;
    let n = (x.len() as f64 / ratio).round() as usize;
    let pi = std::f64::consts::PI;
    (0..n)
        .map(|i| {
            let t = i as f64 * ratio;
            let c = t.floor() as i64;
            let mut s = 0.0;
            for k in (c - HALF).max(0)..=(c + HALF).min(x.len() as i64 - 1) {
                let d = t - k as f64;
                let sinc = if d.abs() < 1e-9 {
                    1.0
                } else {
                    (pi * d * cut).sin() / (pi * d * cut)
                };
                let win = 0.5 + 0.5 * (pi * d / (HALF as f64 + 1.0)).cos();
                s += x[k as usize] as f64 * sinc * win * cut;
            }
            s as f32
        })
        .collect()
}

/// Encodes mono samples at [`RATE`] Hz.
pub fn encode(mono: &[f32], bitrate: i32) -> Option<Encoded> {
    let mut enc = OpusEncoder::new(RATE as i32, 1, Application::Audio).ok()?;
    enc.bitrate_bps = bitrate;
    let pre_skip = enc.lookahead();
    let total = mono.len() + pre_skip;
    let frames = total.div_ceil(FRAME);
    let mut buf = mono.to_vec();
    buf.resize(frames * FRAME, 0.0);
    let mut packet = vec![0u8; MAX_PACKET_BYTES];
    let mut packets = Vec::with_capacity(frames);
    for block in buf.as_chunks::<FRAME>().0 {
        let n = enc.encode(block, FRAME, &mut packet).ok()?;
        packets.push(packet[..n].to_vec());
    }
    Some(Encoded {
        samples: mono.len() as u32,
        pre_skip: u16::try_from(pre_skip).ok()?,
        packets,
    })
}

/// Decodes one AUDO entry and encodes it as a sound of the SFX section.
pub fn convert(bytes: &[u8]) -> Option<Encoded> {
    let pcm = decode(bytes)?;
    encode(&resample(&pcm.mono(), pcm.rate, sound::RATE), BITRATE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        let align = channels * bits / 8;
        v.extend_from_slice(&(rate * align as u32).to_le_bytes());
        v.extend_from_slice(&align.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        // A chunk that the reader must skip.
        v.extend_from_slice(b"LIST");
        v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(&[0, 0, 0, 0]);
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    fn tone(rate: u32, hz: f64, secs: f64) -> Vec<f32> {
        let n = (rate as f64 * secs) as usize;
        (0..n)
            .map(|i| {
                (0.5 * (2.0 * std::f64::consts::PI * hz * i as f64 / rate as f64).sin()) as f32
            })
            .collect()
    }

    #[test]
    fn reads_16_bit_stereo_wav() {
        let mut data = Vec::new();
        for (l, r) in [(1000i16, -1000i16), (32767, 0)] {
            data.extend_from_slice(&l.to_le_bytes());
            data.extend_from_slice(&r.to_le_bytes());
        }
        let pcm = decode(&wav(44_100, 2, 16, &data)).expect("wav");
        assert_eq!((pcm.rate, pcm.channels, pcm.samples.len()), (44_100, 2, 4));
        let mono = pcm.mono();
        assert!(mono[0].abs() < 1e-6);
        assert!((mono[1] - 32767.0 / 65536.0).abs() < 1e-6);
    }

    #[test]
    fn reads_8_bit_wav() {
        let pcm = decode(&wav(22_050, 1, 8, &[128, 255, 0])).expect("wav");
        assert_eq!(pcm.samples, vec![0.0, 127.0 / 128.0, -1.0]);
    }

    #[test]
    fn refuses_other_data() {
        assert_eq!(decode(b"ID3 not audio"), None);
        assert_eq!(decode(&wav(8000, 1, 24, &[0; 6])), None);
    }

    #[test]
    fn resample_keeps_length_and_tone() {
        let x = tone(44_100, 440.0, 1.0);
        let y = resample(&x, 44_100, RATE);
        assert_eq!(y.len(), RATE as usize);
        let want = tone(RATE, 440.0, 1.0);
        let err: f32 = y[100..y.len() - 100]
            .iter()
            .zip(&want[100..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(err < 0.02, "largest error {err}");
    }

    #[test]
    fn opus_round_trip_keeps_length_and_tone() {
        let x = tone(RATE, 440.0, 0.5);
        let enc = encode(&x, BITRATE).expect("encode");
        let y = enc.decode().expect("decode");
        assert_eq!(y.len(), x.len());
        // The decoded tone correlates with the input.
        let dot: f32 = x.iter().zip(&y).map(|(a, b)| a * b).sum();
        let xx: f32 = x.iter().map(|a| a * a).sum();
        let yy: f32 = y.iter().map(|a| a * a).sum();
        let corr = dot / (xx.sqrt() * yy.sqrt());
        assert!(corr > 0.9, "correlation {corr}");
    }
}
