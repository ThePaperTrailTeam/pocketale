//! Runs a GameMaker 1.4 game: instances, events, rooms and built-in
//! functions. The renderer and the mixer read the draw commands and the
//! sounds that play.

pub mod audio;
pub mod builtins;
pub mod collide;
pub mod data;
pub mod draw;
pub mod files;
pub mod game;
pub mod instance;
pub mod paths;
pub mod roomstate;
pub mod state;
pub mod text;
pub mod vars;

#[cfg(test)]
mod tests;

pub use data::GameData;
pub use game::Game;
