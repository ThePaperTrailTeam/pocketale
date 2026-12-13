//! State that built-in functions keep between calls.

use std::collections::{BTreeMap, HashMap};

use pocketale_vm::Value;

/// A small random number generator with a fixed seed, so a replay gives
/// the same game. (xorshift64*)
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Default for Rng {
    fn default() -> Self {
        Rng(0x9E37_79B9_7F4A_7C15)
    }
}

impl Rng {
    pub fn seed(&mut self, s: u64) {
        self.0 = s.max(1);
    }

    /// A number in [0, 1).
    pub fn float(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let v = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The sections of an ini file, each with its keys and values.
pub type IniSections = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Debug, Clone, Default)]
pub struct State {
    pub colour: u32,
    pub alpha: f64,
    pub font: i32,
    pub halign: u8,
    pub valign: u8,
    pub rng: Rng,
    /// ds_map: ID to (key text, value), with the keys in insertion order.
    pub maps: HashMap<i32, Vec<(Value, Value)>>,
    pub next_map: i32,
    /// Files that the game writes. The key is the file name.
    pub files: BTreeMap<String, String>,
    /// Open text files: handle to (name, lines, read position, write mode).
    pub open_files: HashMap<i32, (String, Vec<String>, usize, bool)>,
    pub next_file: i32,
    /// The open ini file: name and sections of keys.
    pub ini: Option<(String, IniSections)>,
    /// Sounds that play: sound instance ID to (sound, looping).
    pub playing: HashMap<i32, (i32, bool)>,
    pub next_sound: i32,
    pub view: [[f64; 4]; 8],
    pub view_enabled: bool,
    pub view_visible: [bool; 8],
}

impl State {
    pub fn new() -> State {
        State {
            alpha: 1.0,
            colour: 0xFF_FFFF,
            next_map: 0,
            next_file: 1,
            next_sound: 1,
            ..Default::default()
        }
    }
}
