//! Builds game.utp from the files of a game.

mod build;
pub mod chunks;
pub mod graphics;
pub mod known;
pub mod music;
pub mod sound;
pub mod transcribe;

pub use build::{Error, Line, Report, build};
