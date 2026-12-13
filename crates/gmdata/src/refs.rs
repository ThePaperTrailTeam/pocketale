//! VARI and FUNC: the variables and functions that the bytecode refers to.
//!
//! VARI layout (bytecode 15 or higher): `u32` instance variable count, the
//! same count again, `u32` most locals in one entry, then entries of 20
//! bytes to the end of the chunk: name pointer, `i32` instance type, `i32`
//! variable ID, `u32` occurrence count, and the address of the first
//! occurrence (or -1).
//!
//! FUNC layout (bytecode 15 or higher): `u32` count, then entries of 12
//! bytes: name pointer, `u32` occurrence count, address of the first
//! occurrence. A list of code locals follows. The reader does not need it.
//!
//! An occurrence is an instruction that uses the variable or function. The
//! operand word after the instruction word holds, in its low 27 bits, the
//! byte distance to the next occurrence. The reader follows this chain to
//! know which variable or function each instruction uses.

use std::collections::HashMap;

use crate::{Error, Form, reader::Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub instance_type: i32,
    pub var_id: i32,
    pub occurrences: u32,
    /// The address of the first instruction that uses the variable.
    pub first: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub occurrences: u32,
    pub first: Option<usize>,
}

/// What an instruction at some address refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ref {
    Variable(usize),
    Function(usize),
}

pub fn read_variables(form: &Form<'_>) -> Result<Vec<Variable>, Error> {
    let Some(chunk) = form.chunk(b"VARI") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    let mut out = Vec::new();
    let mut at = chunk.offset + 12;
    while at + 20 <= chunk.end() {
        let first = r.i32(at + 16, "VARI first")?;
        out.push(Variable {
            name: r.string_ptr(at, "VARI name")?.to_owned(),
            instance_type: r.i32(at + 4, "VARI instance type")?,
            var_id: r.i32(at + 8, "VARI ID")?,
            occurrences: r.u32(at + 12, "VARI count")?,
            first: usize::try_from(first).ok(),
        });
        at += 20;
    }
    Ok(out)
}

pub fn read_functions(form: &Form<'_>) -> Result<Vec<Function>, Error> {
    let Some(chunk) = form.chunk(b"FUNC") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    let count = r.u32(chunk.offset, "FUNC count")? as usize;
    if count > chunk.len / 12 {
        return Err(Error::Truncated {
            at: chunk.offset,
            what: "FUNC list",
        });
    }
    (0..count)
        .map(|i| {
            let at = chunk.offset + 4 + i * 12;
            let first = r.i32(at + 8, "FUNC first")?;
            Ok(Function {
                name: r.string_ptr(at, "FUNC name")?.to_owned(),
                occurrences: r.u32(at + 4, "FUNC count")?,
                first: usize::try_from(first).ok(),
            })
        })
        .collect()
}

/// Follows every occurrence chain. Returns, for each instruction address
/// that uses a variable or function, the index of that variable or function.
pub fn resolve(
    form: &Form<'_>,
    variables: &[Variable],
    functions: &[Function],
) -> Result<HashMap<usize, Ref>, Error> {
    let r = Reader::new(form.data);
    let mut out = HashMap::new();
    let mut walk =
        |first: Option<usize>, count: u32, make: &dyn Fn() -> Ref| -> Result<(), Error> {
            let Some(mut addr) = first else { return Ok(()) };
            for _ in 0..count {
                let operand = r.u32(addr + 4, "reference operand")?;
                out.insert(addr, make());
                addr += (operand & 0x07FF_FFFF) as usize;
            }
            Ok(())
        };
    for (i, v) in variables.iter().enumerate() {
        walk(v.first, v.occurrences, &|| Ref::Variable(i))?;
    }
    for (i, f) in functions.iter().enumerate() {
        walk(f.first, f.occurrences, &|| Ref::Function(i))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    #[test]
    fn follows_the_occurrence_chains() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let x = w.string("x");
        let f = w.string("show");
        w.end_chunk();
        // Code: three instructions with an operand each. 0 and 2 use x,
        // 1 calls show.
        w.begin_chunk(b"CODE");
        w.u32(0);
        let i0 = w.pos();
        w.u32(0xC3_00_00_00);
        w.u32(16); // next occurrence of x is 16 bytes on
        let i1 = w.pos();
        w.u32(0xD9_00_00_00);
        w.u32(0);
        let i2 = w.pos();
        w.u32(0x45_00_00_00);
        w.u32(0);
        w.end_chunk();
        w.begin_chunk(b"FUNC");
        w.u32(1);
        w.u32(f);
        w.u32(1);
        w.u32(i1);
        w.u32(0); // no code locals
        w.end_chunk();
        w.begin_chunk(b"VARI");
        w.u32(1);
        w.u32(1);
        w.u32(0);
        w.u32(x);
        w.i32(-1);
        w.i32(0);
        w.u32(2);
        w.u32(i0);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let vars = read_variables(&form).unwrap();
        let funcs = read_functions(&form).unwrap();
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0].name, "x");
        assert_eq!(funcs[0].name, "show");
        let refs = resolve(&form, &vars, &funcs).unwrap();
        assert_eq!(refs.get(&(i0 as usize)), Some(&Ref::Variable(0)));
        assert_eq!(refs.get(&(i2 as usize)), Some(&Ref::Variable(0)));
        assert_eq!(refs.get(&(i1 as usize)), Some(&Ref::Function(0)));
        assert_eq!(refs.len(), 3);
    }
}
