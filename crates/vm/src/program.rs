//! A loaded program: decoded code with jump targets as instruction indexes,
//! and the variables, functions and strings that the code refers to.

use std::{collections::HashMap, rc::Rc};

use crate::decode::{DecodeError, Decoded, Instr};
use crate::value::Value;

/// Where a variable lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    /// A variable of an instance, by its ID.
    Instance(u32),
    /// A global variable, by its ID.
    Global(u32),
    /// A local variable of the running code, by its ID.
    Local(u32),
    /// A built-in variable that the host provides, by name.
    Builtin(Rc<str>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Var {
    pub name: Rc<str>,
    pub slot: Slot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Func {
    /// A script of the game: the index of its code.
    Script(usize),
    /// A function that the host provides, by name.
    Builtin(Rc<str>),
}

/// The code of one script or event.
#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    pub name: String,
    pub instrs: Vec<Instr>,
    /// For a jump instruction: the index of its target. The index can be
    /// `instrs.len()`, the end of the code. Other instructions: `u32::MAX`.
    pub targets: Vec<u32>,
}

impl Code {
    /// Builds the code from decoded instructions and resolves the jumps.
    pub fn new(name: String, decoded: Vec<Decoded>, end: usize) -> Result<Code, DecodeError> {
        let index: HashMap<usize, u32> = decoded
            .iter()
            .enumerate()
            .map(|(i, d)| (d.addr, i as u32))
            .collect();
        let mut targets = Vec::with_capacity(decoded.len());
        for d in &decoded {
            let offset = match d.instr {
                Instr::B(o) | Instr::Bt(o) | Instr::Bf(o) | Instr::PushEnv(o) => Some(o),
                Instr::PopEnv(Some(o)) => Some(o),
                _ => None,
            };
            let t = match offset {
                None => u32::MAX,
                Some(o) => {
                    let addr = d.addr as i64 + o as i64 * 4;
                    if addr == end as i64 {
                        decoded.len() as u32
                    } else {
                        *usize::try_from(addr)
                            .ok()
                            .and_then(|a| index.get(&a))
                            .ok_or(DecodeError::Truncated { at: d.addr })?
                    }
                }
            };
            targets.push(t);
        }
        Ok(Code {
            name,
            instrs: decoded.into_iter().map(|d| d.instr).collect(),
            targets,
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Program {
    pub codes: Vec<Code>,
    pub vars: Vec<Var>,
    pub funcs: Vec<Func>,
    pub strings: Vec<Value>,
    /// The index of each code by its name.
    pub by_name: HashMap<String, usize>,
}
