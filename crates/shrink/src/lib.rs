//! Builds game.utp from the files of a game.

mod build;
pub mod chunks;
pub mod graphics;
pub mod sound;

pub use build::{Error, Line, Report, build};
