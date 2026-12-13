//! Reads the data.win file of a GameMaker 1.4 game.
//!
//! The file is a FORM: the magic `FORM`, a 32-bit length, then a list of
//! chunks. Each chunk has a 4-byte name, a 32-bit length, and its data.
//! All numbers are little endian. A pointer is an offset from the start of
//! the file.

pub mod audio;
pub mod code;
mod error;
mod form;
pub mod game;
pub mod gen8;
pub mod graphics;
pub mod ogg;
pub mod path;
pub mod reader;
pub mod refs;
pub mod room;
pub mod strg;
pub mod tpag;
pub mod txtr;
pub mod world;

#[cfg(any(test, feature = "test-writer"))]
pub mod writer;

pub use error::Error;
pub use form::{Chunk, Form};
pub use game::Game;
