//! Builds a `Program` from a game data file.

use std::{collections::HashMap, fmt, rc::Rc};

use pocketale_gmdata::{Form, Game, refs};

use crate::decode::{self, DecodeError};
use crate::program::{Code, Func, Program, Slot, Var};
use crate::value::Value;

/// The VARI ID of a built-in variable.
const BUILTIN_ID: i32 = -6;
const LOCAL_TYPE: i32 = -7;
const GLOBAL_TYPE: i32 = -5;
/// The prefix of the code name of a script.
pub const SCRIPT_PREFIX: &str = "gml_Script_";

#[derive(Debug)]
pub enum LoadError {
    Data(pocketale_gmdata::Error),
    Decode { code: String, error: DecodeError },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Data(e) => write!(f, "{e}"),
            LoadError::Decode { code, error } => write!(f, "{code}: {error:?}"),
        }
    }
}

impl std::error::Error for LoadError {}

impl From<pocketale_gmdata::Error> for LoadError {
    fn from(e: pocketale_gmdata::Error) -> Self {
        LoadError::Data(e)
    }
}

impl Program {
    /// Decodes every code entry and resolves the variables, functions and
    /// strings. An entry with no bytecode becomes empty code.
    pub fn load(form: &Form<'_>) -> Result<Program, LoadError> {
        let game = Game::read(form)?;
        let variables = refs::read_variables(form)?;
        let functions = refs::read_functions(form)?;
        let map = refs::resolve(form, &variables, &functions)?;

        let mut codes = Vec::with_capacity(game.code.len());
        let mut by_name = HashMap::new();
        for c in &game.code {
            let decoded = if c.len == 0 {
                Vec::new()
            } else {
                decode::decode(form.data, c.bytecode, c.len, &map).map_err(|error| {
                    LoadError::Decode {
                        code: c.name.clone(),
                        error,
                    }
                })?
            };
            let code = Code::new(c.name.clone(), decoded, c.bytecode + c.len).map_err(|error| {
                LoadError::Decode {
                    code: c.name.clone(),
                    error,
                }
            })?;
            by_name.insert(c.name.clone(), codes.len());
            codes.push(code);
        }

        let vars = variables
            .iter()
            .map(|v| {
                let name: Rc<str> = Rc::from(v.name.as_str());
                let slot = if v.var_id == BUILTIN_ID {
                    Slot::Builtin(name.clone())
                } else if v.instance_type == LOCAL_TYPE {
                    Slot::Local(v.var_id as u32)
                } else if v.instance_type == GLOBAL_TYPE {
                    Slot::Global(v.var_id as u32)
                } else {
                    Slot::Instance(v.var_id as u32)
                };
                Var { name, slot }
            })
            .collect();

        let funcs = functions
            .iter()
            .map(
                |f| match by_name.get(&format!("{SCRIPT_PREFIX}{}", f.name)) {
                    Some(&i) => Func::Script(i),
                    None => Func::Builtin(Rc::from(f.name.as_str())),
                },
            )
            .collect();

        let strings = game
            .strings
            .iter()
            .map(|s| {
                let text = form
                    .data
                    .get(s.offset + 4..s.offset + 4 + s.len)
                    .unwrap_or_default();
                Value::str(&String::from_utf8_lossy(text))
            })
            .collect();

        Ok(Program {
            codes,
            vars,
            funcs,
            strings,
            by_name,
        })
    }

    /// The names of the built-in functions that the code calls.
    pub fn builtin_names(&self) -> Vec<Rc<str>> {
        let mut names: Vec<Rc<str>> = self
            .funcs
            .iter()
            .filter_map(|f| match f {
                Func::Builtin(n) => Some(n.clone()),
                Func::Script(_) => None,
            })
            .collect();
        names.sort();
        names.dedup();
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_gmdata::writer::FormWriter;

    #[test]
    fn loads_a_script_that_calls_a_builtin() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        let slots = w.ptr_list(4);
        let mut strs = Vec::new();
        for (slot, s) in slots
            .iter()
            .zip(["gml_Script_hello", "hello", "show", "hi"])
        {
            let at = w.pos();
            w.patch(*slot, at);
            strs.push(w.string(s));
        }
        w.end_chunk();
        // Bytecode: push.s 3 ("hi"); call show (1); popz.v; exit
        w.begin_chunk(b"CODE");
        let slots = w.ptr_list(1);
        let blob = w.pos();
        w.u32(0xC0_06_00_00);
        w.u32(3);
        let call = w.pos();
        w.u32(0xD9_02_00_01);
        w.u32(0);
        w.u32(0x9E_05_00_00);
        w.u32(0x9D_00_00_00);
        let entry = w.pos();
        w.patch(slots[0], entry);
        w.u32(strs[0]);
        w.u32(24);
        w.u16(0);
        w.u16(0);
        let field = w.pos();
        w.i32(blob as i32 - field as i32);
        w.u32(0);
        w.end_chunk();
        w.begin_chunk(b"FUNC");
        w.u32(1);
        w.u32(strs[2]);
        w.u32(1);
        w.u32(call);
        w.u32(0);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let p = Program::load(&form).unwrap();
        assert_eq!(p.codes.len(), 1);
        assert_eq!(p.codes[0].instrs.len(), 4);
        assert_eq!(p.by_name.get("gml_Script_hello"), Some(&0));
        assert_eq!(p.funcs, [Func::Builtin(Rc::from("show"))]);
        assert_eq!(p.strings[3], Value::str("hi"));
        assert_eq!(p.builtin_names(), [Rc::from("show")]);
    }
}
