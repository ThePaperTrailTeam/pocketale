//! Decodes and runs the bytecode of a GameMaker 1.4 game (bytecode 15 and
//! 16).

pub mod decode;
pub mod interp;
pub mod load;
pub mod program;
pub mod value;

#[cfg(test)]
mod tests;

pub use interp::{Ctx, Host, VmError, run};
pub use program::{Code, Func, Program, Slot, Var};
pub use value::{Array, Value};
