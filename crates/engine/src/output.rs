//! The audio device. A thread of the device asks the mixer for samples.
//! With no device, the game plays with no sound.

use std::sync::{Arc, Mutex};

use pocketale_runtime::audio::AudioCmd;
use tinyaudio::{OutputDevice, OutputDeviceParameters, run_output_device};

use crate::mixer::{Clip, Mixer};

/// The sample rate of the device.
pub const RATE: u32 = 48_000;
const CHANNELS: usize = 2;

pub struct Output {
    mixer: Arc<Mutex<Mixer>>,
    _device: Option<OutputDevice>,
    /// True when a device plays the mix.
    pub open: bool,
}

impl Output {
    /// Opens the default device.
    pub fn open() -> Output {
        let mixer = Arc::new(Mutex::new(Mixer::new(RATE)));
        let params = OutputDeviceParameters {
            channels_count: CHANNELS,
            sample_rate: RATE as usize,
            // About 21 ms in each callback.
            channel_sample_count: 1024,
        };
        let m = Arc::clone(&mixer);
        let device = run_output_device(params, move |data| match m.lock() {
            Ok(mut mixer) => mixer.mix(data, CHANNELS),
            Err(_) => data.fill(0.0),
        })
        .ok();
        Output {
            mixer,
            open: device.is_some(),
            _device: device,
        }
    }

    /// Gives the commands of one frame to the mixer.
    pub fn apply(&self, cmds: &[AudioCmd], clips: &[Option<(Clip, f32)>]) {
        if cmds.is_empty() {
            return;
        }
        if let Ok(mut mixer) = self.mixer.lock() {
            for c in cmds {
                mixer.apply(c, |s| {
                    usize::try_from(s).ok().and_then(|s| clips.get(s)?.clone())
                });
            }
        }
    }
}
