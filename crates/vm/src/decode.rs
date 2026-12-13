//! Decodes GameMaker bytecode into instructions.
//!
//! An instruction is one 32-bit word, little endian. The top byte is the
//! opcode. For most opcodes, the third byte holds two data types (low and
//! high nibble), and the low 16 bits hold an extra value. Some opcodes have
//! one operand word after the instruction word:
//!
//! - `push` of a double or a 64-bit integer: 8 bytes;
//! - `push` of a 32-bit integer, a string index or a variable: 4 bytes;
//! - `pop` to a variable (all types but int16): 4 bytes;
//! - `call`: 4 bytes, the function reference.
//!
//! A jump holds its offset in the low 23 bits, signed, in units of 4 bytes.
//! The offset of `popenv` is 0xF00000 when the code leaves a `with` block
//! early.

use std::collections::HashMap;

use pocketale_gmdata::refs::Ref;

/// A data type of the bytecode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Double,
    Float,
    Int32,
    Int64,
    Bool,
    Var,
    Str,
    Int16,
}

impl Type {
    fn from_nibble(n: u8) -> Option<Type> {
        Some(match n {
            0 => Type::Double,
            1 => Type::Float,
            2 => Type::Int32,
            3 => Type::Int64,
            4 => Type::Bool,
            5 => Type::Var,
            6 => Type::Str,
            0xF => Type::Int16,
            _ => return None,
        })
    }
}

/// A comparison of `cmp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    Lt,
    Le,
    Eq,
    Ne,
    Ge,
    Gt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Mul,
    Div,
    Rem,
    Mod,
    Add,
    Sub,
    And,
    Or,
    Xor,
    Shl,
    Shr,
}

/// How a variable operand is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarKind {
    /// An array element. The index (and the instance) are on the stack.
    Array,
    /// The instance is on the stack.
    StackTop,
    /// A plain variable of the instance that the instruction names.
    Normal,
    /// The instance is a room instance ID.
    Instance,
}

/// A variable operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VarRef {
    /// The index into the VARI list.
    pub var: usize,
    pub kind: VarKind,
    /// The instance type from the instruction: -1 self, -2 other, -5
    /// global, -6 built-in, -7 local, or an object index.
    pub instance: i16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instr {
    Conv {
        from: Type,
        to: Type,
    },
    Bin {
        op: BinOp,
        a: Type,
        b: Type,
    },
    Neg(Type),
    Not(Type),
    Cmp {
        cmp: Cmp,
        a: Type,
        b: Type,
    },
    /// Pops a value into a variable. With `int_first` (`pop.i.v`), the
    /// value is on top of the stack, above the instance and the index.
    /// Otherwise it is below them.
    Pop {
        var: VarRef,
        value: Type,
        int_first: bool,
    },
    /// `pop.e.v` with int16: swaps stack items for array writes. `extra` is
    /// the low byte of the instruction.
    PopSwap {
        extra: u8,
    },
    Dup {
        ty: Type,
        extra: u8,
    },
    Ret(Type),
    Exit,
    Popz(Type),
    /// Jumps by `offset` instructions words (of 4 bytes) from this one.
    B(i32),
    Bt(i32),
    Bf(i32),
    PushEnv(i32),
    /// `None` means: leave the `with` block now.
    PopEnv(Option<i32>),
    PushDouble(f64),
    PushInt32(i32),
    PushInt64(i64),
    PushInt16(i16),
    PushBool(bool),
    /// An index into the string table.
    PushStr(u32),
    /// Pushes a variable. `scope` is the opcode: push, pushloc, pushglb,
    /// pushbltn.
    PushVar {
        var: VarRef,
        scope: u8,
    },
    Call {
        func: usize,
        argc: u16,
    },
    Break(i16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    UnknownOpcode {
        at: usize,
        opcode: u8,
    },
    BadType {
        at: usize,
    },
    Truncated {
        at: usize,
    },
    /// A variable or call instruction with no reference chain to it.
    NoReference {
        at: usize,
    },
}

/// One decoded instruction and its address in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    pub addr: usize,
    pub instr: Instr,
}

fn word(data: &[u8], at: usize) -> Result<u32, DecodeError> {
    let b = data.get(at..at + 4).ok_or(DecodeError::Truncated { at })?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn jump(w: u32) -> i32 {
    let v = w & 0x7F_FFFF;
    if v & 0x40_0000 != 0 {
        (v | 0xFF80_0000) as i32
    } else {
        v as i32
    }
}

fn var_ref(
    refs: &HashMap<usize, Ref>,
    at: usize,
    operand: u32,
    instance: i16,
) -> Result<VarRef, DecodeError> {
    let var = match refs.get(&at) {
        Some(Ref::Variable(v)) => *v,
        _ => return Err(DecodeError::NoReference { at }),
    };
    let kind = match (operand >> 24) as u8 & 0xF8 {
        0x00 => VarKind::Array,
        0x80 => VarKind::StackTop,
        0xE0 => VarKind::Instance,
        _ => VarKind::Normal,
    };
    Ok(VarRef {
        var,
        kind,
        instance,
    })
}

/// Decodes `len` bytes of bytecode at `start` in `data`.
pub fn decode(
    data: &[u8],
    start: usize,
    len: usize,
    refs: &HashMap<usize, Ref>,
) -> Result<Vec<Decoded>, DecodeError> {
    let mut out = Vec::new();
    let mut at = start;
    let end = start + len;
    while at < end {
        let w = word(data, at)?;
        let op = (w >> 24) as u8;
        let b2 = ((w >> 16) & 0xFF) as u8;
        let low = (w & 0xFFFF) as u16;
        let t1 = || Type::from_nibble(b2 & 0xF).ok_or(DecodeError::BadType { at });
        let t2 = || Type::from_nibble(b2 >> 4).ok_or(DecodeError::BadType { at });
        let mut size = 4;
        let instr = match op {
            0x07 => Instr::Conv {
                from: t1()?,
                to: t2()?,
            },
            0x08..=0x10 | 0x13 | 0x14 => {
                let bop = match op {
                    0x08 => BinOp::Mul,
                    0x09 => BinOp::Div,
                    0x0A => BinOp::Rem,
                    0x0B => BinOp::Mod,
                    0x0C => BinOp::Add,
                    0x0D => BinOp::Sub,
                    0x0E => BinOp::And,
                    0x0F => BinOp::Or,
                    0x10 => BinOp::Xor,
                    0x13 => BinOp::Shl,
                    _ => BinOp::Shr,
                };
                Instr::Bin {
                    op: bop,
                    a: t1()?,
                    b: t2()?,
                }
            }
            0x11 => Instr::Neg(t1()?),
            0x12 => Instr::Not(t1()?),
            0x15 => {
                let cmp = match (w >> 8) & 0xFF {
                    1 => Cmp::Lt,
                    2 => Cmp::Le,
                    3 => Cmp::Eq,
                    4 => Cmp::Ne,
                    5 => Cmp::Ge,
                    6 => Cmp::Gt,
                    _ => return Err(DecodeError::BadType { at }),
                };
                Instr::Cmp {
                    cmp,
                    a: t1()?,
                    b: t2()?,
                }
            }
            0x45 => {
                if t1()? == Type::Int16 {
                    Instr::PopSwap {
                        extra: (w & 0xFF) as u8,
                    }
                } else {
                    let operand = word(data, at + 4)?;
                    size = 8;
                    Instr::Pop {
                        var: var_ref(refs, at, operand, low as i16)?,
                        value: t2()?,
                        int_first: t1()? == Type::Int32,
                    }
                }
            }
            0x86 => Instr::Dup {
                ty: t1()?,
                extra: (w & 0xFF) as u8,
            },
            0x9C => Instr::Ret(t1()?),
            0x9D => Instr::Exit,
            0x9E => Instr::Popz(t1()?),
            0xB6 => Instr::B(jump(w)),
            0xB7 => Instr::Bt(jump(w)),
            0xB8 => Instr::Bf(jump(w)),
            0xBA => Instr::PushEnv(jump(w)),
            0xBB => {
                if w & 0xFF_FFFF == 0xF0_0000 {
                    Instr::PopEnv(None)
                } else {
                    Instr::PopEnv(Some(jump(w)))
                }
            }
            0xC0..=0xC3 | 0x84 => {
                let ty = Type::from_nibble(b2).ok_or(DecodeError::BadType { at })?;
                match ty {
                    Type::Double => {
                        let b = data
                            .get(at + 4..at + 12)
                            .ok_or(DecodeError::Truncated { at })?;
                        size = 12;
                        Instr::PushDouble(f64::from_le_bytes(
                            b.try_into().map_err(|_| DecodeError::Truncated { at })?,
                        ))
                    }
                    Type::Int64 => {
                        let b = data
                            .get(at + 4..at + 12)
                            .ok_or(DecodeError::Truncated { at })?;
                        size = 12;
                        Instr::PushInt64(i64::from_le_bytes(
                            b.try_into().map_err(|_| DecodeError::Truncated { at })?,
                        ))
                    }
                    Type::Int32 => {
                        size = 8;
                        Instr::PushInt32(word(data, at + 4)? as i32)
                    }
                    Type::Bool => {
                        size = 8;
                        Instr::PushBool(word(data, at + 4)? != 0)
                    }
                    Type::Str => {
                        size = 8;
                        Instr::PushStr(word(data, at + 4)?)
                    }
                    Type::Var => {
                        let operand = word(data, at + 4)?;
                        size = 8;
                        Instr::PushVar {
                            var: var_ref(refs, at, operand, low as i16)?,
                            scope: op,
                        }
                    }
                    Type::Int16 => Instr::PushInt16(low as i16),
                    Type::Float => return Err(DecodeError::BadType { at }),
                }
            }
            0xD9 => {
                size = 8;
                match refs.get(&at) {
                    Some(Ref::Function(f)) => Instr::Call {
                        func: *f,
                        argc: low,
                    },
                    _ => return Err(DecodeError::NoReference { at }),
                }
            }
            0xFF => Instr::Break(low as i16),
            opcode => return Err(DecodeError::UnknownOpcode { at, opcode }),
        };
        out.push(Decoded { addr: at, instr });
        at += size;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn decodes_push_arithmetic_and_jumps() {
        // push.i 5; pushi.e 3; add.i.i; b -3 (words); bf +2
        let code = bytes(&[
            0xC0_02_00_00,
            5,
            0x84_0F_00_03,
            0x0C_22_00_00,
            0xB6_7F_FF_FD,
            0xB8_00_00_02,
        ]);
        let d = decode(&code, 0, code.len(), &HashMap::new()).unwrap();
        let instrs: Vec<Instr> = d.into_iter().map(|d| d.instr).collect();
        assert_eq!(
            instrs,
            [
                Instr::PushInt32(5),
                Instr::PushInt16(3),
                Instr::Bin {
                    op: BinOp::Add,
                    a: Type::Int32,
                    b: Type::Int32
                },
                Instr::B(-3),
                Instr::Bf(2),
            ]
        );
    }

    #[test]
    fn decodes_variables_and_calls_through_the_references() {
        // pushglb.v global.x ; call show (argc 1); pop.v.v self.x
        let code = bytes(&[
            0xC2_05_FF_FB,
            0xA000_0000,
            0xD9_02_00_01,
            0,
            0x45_55_FF_FF,
            0xA000_0000,
        ]);
        let mut refs = HashMap::new();
        refs.insert(0, Ref::Variable(3));
        refs.insert(8, Ref::Function(7));
        refs.insert(16, Ref::Variable(3));
        let d = decode(&code, 0, code.len(), &refs).unwrap();
        assert_eq!(
            d[0].instr,
            Instr::PushVar {
                var: VarRef {
                    var: 3,
                    kind: VarKind::Normal,
                    instance: -5
                },
                scope: 0xC2
            }
        );
        assert_eq!(d[1].instr, Instr::Call { func: 7, argc: 1 });
        assert_eq!(
            d[2].instr,
            Instr::Pop {
                var: VarRef {
                    var: 3,
                    kind: VarKind::Normal,
                    instance: -1
                },
                value: Type::Var,
                int_first: false,
            }
        );
        assert_eq!(d[2].addr, 16);
    }

    #[test]
    fn pop_i_v_takes_the_value_first() {
        // pop.i.v self.x: the low nibble is the type int32 (2).
        let code = bytes(&[0x45_52_FF_FF, 0xA000_0000]);
        let mut refs = HashMap::new();
        refs.insert(0, Ref::Variable(3));
        let d = decode(&code, 0, code.len(), &refs).unwrap();
        assert!(matches!(
            d[0].instr,
            Instr::Pop {
                value: Type::Var,
                int_first: true,
                ..
            }
        ));
    }

    #[test]
    fn variable_without_reference_is_an_error() {
        let code = bytes(&[0xC0_05_FF_FF, 0xA000_0000]);
        assert_eq!(
            decode(&code, 0, 8, &HashMap::new()),
            Err(DecodeError::NoReference { at: 0 })
        );
    }

    #[test]
    fn unknown_opcode_and_truncation_are_errors() {
        let code = bytes(&[0x01_00_00_00]);
        assert!(matches!(
            decode(&code, 0, 4, &HashMap::new()),
            Err(DecodeError::UnknownOpcode { .. })
        ));
        let code = bytes(&[0xC0_02_00_00]);
        assert!(matches!(
            decode(&code, 0, 8, &HashMap::new()),
            Err(DecodeError::Truncated { .. })
        ));
    }

    #[test]
    fn popenv_drop_has_no_offset() {
        let code = bytes(&[0xBB_F0_00_00, 0xBB_00_00_03]);
        let d = decode(&code, 0, 8, &HashMap::new()).unwrap();
        assert_eq!(d[0].instr, Instr::PopEnv(None));
        assert_eq!(d[1].instr, Instr::PopEnv(Some(3)));
    }
}
