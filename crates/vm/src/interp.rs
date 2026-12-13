//! Runs the code of a program.
//!
//! The host owns the instances and provides the built-in variables and
//! functions. The interpreter calls back into the host, and the host can
//! call `run` again (for example to run a Create event from
//! `instance_create`).

use std::{collections::HashMap, fmt, rc::Rc};

use crate::decode::{BinOp, Cmp, Instr, Type, VarKind, VarRef};
use crate::program::{Func, Program, Slot};
use crate::value::{Array, Value};

/// Special instance values of GML.
pub const SELF: i32 = -1;
pub const OTHER: i32 = -2;
pub const ALL: i32 = -3;
pub const NOONE: i32 = -4;
pub const GLOBAL: i32 = -5;
pub const LOCAL: i32 = -7;
pub const STACKTOP: i32 = -9;
/// The first instance ID. A smaller positive value is an object index.
pub const FIRST_INSTANCE: i32 = 100_000;

/// GameMaker compares real numbers with this tolerance.
pub const EPSILON: f64 = 0.000_01;

#[derive(Debug, Clone, PartialEq)]
pub struct VmError {
    pub code: String,
    pub instr: usize,
    pub message: String,
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at instruction {}: {}",
            self.code, self.instr, self.message
        )
    }
}

impl std::error::Error for VmError {}

/// The context of one run, which built-in functions can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ctx {
    pub self_id: i32,
    pub other_id: i32,
}

/// What the interpreter needs from the game.
pub trait Host {
    fn program(&self) -> Rc<Program>;
    /// The IDs of the live instances that `target` names: an instance ID,
    /// an object index (with its child objects), or `ALL`.
    fn instances_of(&self, target: i32) -> Vec<i32>;
    fn get_var(&self, inst: i32, id: u32) -> Option<Value>;
    fn set_var(&mut self, inst: i32, id: u32, v: Value);
    fn get_global(&self, id: u32) -> Option<Value>;
    fn set_global(&mut self, id: u32, v: Value);
    /// A built-in variable of an instance (or of the game, for `GLOBAL`).
    fn get_builtin(&mut self, inst: i32, name: &str, index: Option<i64>) -> Result<Value, String>;
    fn set_builtin(
        &mut self,
        inst: i32,
        name: &str,
        index: Option<i64>,
        v: Value,
    ) -> Result<(), String>;
    /// A built-in function.
    fn call(&mut self, ctx: Ctx, name: &str, args: &[Value]) -> Result<Value, String>;
}

/// A stack item: the value and the type that the bytecode gave it. The
/// type sets the size that `dup` counts.
#[derive(Debug, Clone)]
struct Item {
    v: Value,
    ty: Type,
}

fn size(ty: Type) -> usize {
    match ty {
        Type::Var => 16,
        Type::Double | Type::Int64 => 8,
        _ => 4,
    }
}

fn wider(a: Type, b: Type) -> Type {
    if size(a) >= size(b) { a } else { b }
}

struct Env {
    list: Vec<i32>,
    index: usize,
    saved: Ctx,
}

struct Frame<'a, H: Host + ?Sized> {
    host: &'a mut H,
    prog: Rc<Program>,
    code: usize,
    ctx: Ctx,
    args: Vec<Value>,
    locals: HashMap<u32, Value>,
    stack: Vec<Item>,
    envs: Vec<Env>,
    pc: usize,
}

/// Runs code `code` for instance `self_id` and returns its result.
pub fn run<H: Host + ?Sized>(
    host: &mut H,
    code: usize,
    ctx: Ctx,
    args: Vec<Value>,
) -> Result<Value, VmError> {
    let prog = host.program();
    let mut f = Frame {
        host,
        prog,
        code,
        ctx,
        args,
        locals: HashMap::new(),
        stack: Vec::new(),
        envs: Vec::new(),
        pc: 0,
    };
    f.exec()
}

impl<H: Host + ?Sized> Frame<'_, H> {
    fn err(&self, message: impl Into<String>) -> VmError {
        VmError {
            code: self
                .prog
                .codes
                .get(self.code)
                .map(|c| c.name.clone())
                .unwrap_or_default(),
            instr: self.pc,
            message: message.into(),
        }
    }

    fn pop(&mut self) -> Result<Item, VmError> {
        self.stack
            .pop()
            .ok_or_else(|| self.err("the stack is empty"))
    }

    fn pop_v(&mut self) -> Result<Value, VmError> {
        Ok(self.pop()?.v)
    }

    fn push(&mut self, v: Value, ty: Type) {
        self.stack.push(Item { v, ty });
    }

    fn real(&self, v: &Value) -> Result<f64, VmError> {
        v.as_real()
            .ok_or_else(|| self.err(format!("a number was expected, not {v:?}")))
    }

    /// Turns an instance value into the IDs it names.
    fn targets(&self, target: i32) -> Vec<i32> {
        match target {
            SELF => vec![self.ctx.self_id],
            OTHER => vec![self.ctx.other_id],
            NOONE => Vec::new(),
            _ => self.host.instances_of(target),
        }
    }

    /// Finds the instance of a variable access from the stack and the
    /// instruction. Returns the instance value and the array index.
    fn access(&mut self, var: &VarRef) -> Result<(i32, Option<i64>), VmError> {
        let mut index = None;
        let mut target = var.instance as i32;
        if target == STACKTOP || var.kind == VarKind::StackTop {
            target = self.target_from_stack()?;
        } else if var.kind == VarKind::Array {
            let i = self.pop_v()?;
            index = Some(
                i.as_int()
                    .ok_or_else(|| self.err("the array index is not a number"))?,
            );
            target = self.pop_v()?.as_int().unwrap_or(SELF as i64) as i32;
            if target == STACKTOP {
                target = self.target_from_stack()?;
            }
        }
        Ok((target, index))
    }

    fn target_from_stack(&mut self) -> Result<i32, VmError> {
        let v = self.pop_v()?;
        v.as_int()
            .map(|i| i as i32)
            .ok_or_else(|| self.err("the instance is not a number"))
    }

    fn read(&mut self, var: &VarRef) -> Result<Value, VmError> {
        let (target, index) = self.access(var)?;
        let info = self
            .prog
            .vars
            .get(var.var)
            .ok_or_else(|| self.err("unknown variable"))?
            .clone();
        let whole = match &info.slot {
            Slot::Local(id) => self.locals.get(id).cloned(),
            Slot::Global(id) => self.host.get_global(*id),
            Slot::Builtin(name) => return self.read_builtin(target, name, index),
            Slot::Instance(id) => {
                if target == GLOBAL {
                    self.host.get_global(*id)
                } else if target == LOCAL {
                    self.locals.get(id).cloned()
                } else {
                    let first = self.targets(target).into_iter().next();
                    first.and_then(|i| self.host.get_var(i, *id))
                }
            }
        };
        let Some(whole) = whole else {
            return Err(self.err(format!("the variable {} is not set", info.name)));
        };
        match index {
            None => Ok(whole),
            Some(i) => match &whole {
                Value::Array(a) => a.get(i).cloned().ok_or_else(|| {
                    self.err(format!("the index {i} of {} is out of range", info.name))
                }),
                _ => Err(self.err(format!("{} is not an array", info.name))),
            },
        }
    }

    fn read_builtin(
        &mut self,
        target: i32,
        name: &str,
        index: Option<i64>,
    ) -> Result<Value, VmError> {
        // The arguments of the running script.
        if let Some(n) = name.strip_prefix("argument") {
            let i = match (n, index) {
                ("", Some(i)) => Some(i as usize),
                ("_count", _) => return Ok(Value::Real(self.args.len() as f64)),
                (digits, _) => digits.parse::<usize>().ok(),
            };
            if let Some(i) = i {
                return Ok(self.args.get(i).cloned().unwrap_or(Value::Undefined));
            }
        }
        let inst = match target {
            SELF => self.ctx.self_id,
            OTHER => self.ctx.other_id,
            GLOBAL => GLOBAL,
            t => self.targets(t).into_iter().next().unwrap_or(NOONE),
        };
        self.host
            .get_builtin(inst, name, index)
            .map_err(|e| self.err(e))
    }

    fn write(&mut self, var: &VarRef, value_type: Type, int_first: bool) -> Result<(), VmError> {
        let early = if int_first { Some(self.pop_v()?) } else { None };
        let (target, index) = self.access(var)?;
        let value = match early {
            Some(v) => v,
            None => self.pop_v()?,
        };
        let _ = value_type;
        let info = self
            .prog
            .vars
            .get(var.var)
            .ok_or_else(|| self.err("unknown variable"))?
            .clone();
        match &info.slot {
            Slot::Local(id) => {
                let cur = self.locals.remove(id);
                let new = Self::store(cur, index, value).map_err(|e| self.err(e))?;
                self.locals.insert(*id, new);
            }
            Slot::Global(id) => {
                let new = Self::store(self.host.get_global(*id), index, value)
                    .map_err(|e| self.err(e))?;
                self.host.set_global(*id, new);
            }
            Slot::Builtin(name) => {
                if let Some(n) = name.strip_prefix("argument") {
                    let i = if n.is_empty() {
                        index.map(|i| i as usize)
                    } else {
                        n.parse().ok()
                    };
                    if let Some(i) = i {
                        if self.args.len() <= i {
                            self.args.resize(i + 1, Value::Undefined);
                        }
                        self.args[i] = value;
                        return Ok(());
                    }
                }
                let insts = match target {
                    SELF => vec![self.ctx.self_id],
                    OTHER => vec![self.ctx.other_id],
                    GLOBAL => vec![GLOBAL],
                    t => self.targets(t),
                };
                for inst in insts {
                    self.host
                        .set_builtin(inst, name, index, value.clone())
                        .map_err(|e| self.err(e))?;
                }
            }
            Slot::Instance(id) => {
                if target == GLOBAL {
                    let new = Self::store(self.host.get_global(*id), index, value)
                        .map_err(|e| self.err(e))?;
                    self.host.set_global(*id, new);
                } else if target == LOCAL {
                    let cur = self.locals.remove(id);
                    let new = Self::store(cur, index, value).map_err(|e| self.err(e))?;
                    self.locals.insert(*id, new);
                } else {
                    for inst in self.targets(target) {
                        let new = Self::store(self.host.get_var(inst, *id), index, value.clone())
                            .map_err(|e| self.err(e))?;
                        self.host.set_var(inst, *id, new);
                    }
                }
            }
        }
        Ok(())
    }

    /// Writes `value` into a variable that holds `cur`, at `index` if the
    /// write is to an array element.
    fn store(cur: Option<Value>, index: Option<i64>, value: Value) -> Result<Value, String> {
        let Some(i) = index else { return Ok(value) };
        let mut arr = match cur {
            Some(Value::Array(a)) => a,
            _ => Rc::new(Array::default()),
        };
        if !Rc::make_mut(&mut arr).set(i, value) {
            return Err(format!("the array index {i} is negative"));
        }
        Ok(Value::Array(arr))
    }

    fn compare(&self, cmp: Cmp, a: &Value, b: &Value) -> Result<bool, VmError> {
        use std::cmp::Ordering;
        let ord = match (a, b) {
            (Value::Str(x), Value::Str(y)) => x.cmp(y),
            _ => {
                let (x, y) = match (a.as_real(), b.as_real()) {
                    (Some(x), Some(y)) => (x, y),
                    _ => {
                        // GameMaker reports an error, except for equality,
                        // where a string never equals a number.
                        return match cmp {
                            Cmp::Eq => Ok(false),
                            Cmp::Ne => Ok(true),
                            _ => Err(self.err(format!("cannot compare {a:?} and {b:?}"))),
                        };
                    }
                };
                if (x - y).abs() < EPSILON {
                    Ordering::Equal
                } else if x < y {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            }
        };
        Ok(match cmp {
            Cmp::Lt => ord == Ordering::Less,
            Cmp::Le => ord != Ordering::Greater,
            Cmp::Eq => ord == Ordering::Equal,
            Cmp::Ne => ord != Ordering::Equal,
            Cmp::Ge => ord != Ordering::Less,
            Cmp::Gt => ord == Ordering::Greater,
        })
    }

    fn binary(&self, op: BinOp, a: &Value, b: &Value) -> Result<Value, VmError> {
        if let (BinOp::Add, Value::Str(x), Value::Str(y)) = (op, a, b) {
            let mut s = String::with_capacity(x.len() + y.len());
            s.push_str(x);
            s.push_str(y);
            return Ok(Value::str(&s));
        }
        let (x, y) = (self.real(a)?, self.real(b)?);
        let int = |v: f64| v as i64;
        Ok(Value::Real(match op {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            BinOp::Div => {
                if y == 0.0 {
                    return Err(self.err("division by zero"));
                }
                x / y
            }
            BinOp::Rem => {
                // The GML operator `div`.
                if int(y) == 0 {
                    return Err(self.err("division by zero"));
                }
                (int(x) / int(y)) as f64
            }
            BinOp::Mod => {
                if y == 0.0 {
                    return Err(self.err("division by zero"));
                }
                x % y
            }
            BinOp::And => (int(x) & int(y)) as f64,
            BinOp::Or => (int(x) | int(y)) as f64,
            BinOp::Xor => (int(x) ^ int(y)) as f64,
            BinOp::Shl => (int(x) << (int(y) & 63)) as f64,
            BinOp::Shr => (int(x) >> (int(y) & 63)) as f64,
        }))
    }

    fn jump(&mut self) {
        self.pc = self.prog.codes[self.code].targets[self.pc] as usize;
    }

    fn exec(&mut self) -> Result<Value, VmError> {
        let prog = self.prog.clone();
        let code = prog
            .codes
            .get(self.code)
            .ok_or_else(|| self.err("unknown code"))?;
        while self.pc < code.instrs.len() {
            let instr = &code.instrs[self.pc];
            match instr {
                Instr::PushDouble(d) => self.push(Value::Real(*d), Type::Double),
                Instr::PushInt32(i) => self.push(Value::Real(*i as f64), Type::Int32),
                Instr::PushInt64(i) => self.push(Value::Real(*i as f64), Type::Int64),
                Instr::PushInt16(i) => self.push(Value::Real(*i as f64), Type::Int16),
                Instr::PushBool(b) => self.push(Value::bool(*b), Type::Bool),
                Instr::PushStr(i) => {
                    let s = prog
                        .strings
                        .get(*i as usize)
                        .cloned()
                        .ok_or_else(|| self.err("unknown string"))?;
                    self.push(s, Type::Str);
                }
                Instr::PushVar { var, .. } => {
                    let v = self.read(var)?;
                    self.push(v, Type::Var);
                }
                Instr::Pop {
                    var,
                    value,
                    int_first,
                } => self.write(var, *value, *int_first)?,
                Instr::PopSwap { extra } => {
                    let e1 = self.pop()?;
                    let e2 = self.pop()?;
                    if *extra == 5 {
                        let e3 = self.pop()?;
                        self.stack.extend([e1, e3, e2]);
                    } else {
                        let e3 = self.pop()?;
                        let e4 = self.pop()?;
                        self.stack.extend([e1, e4, e3, e2]);
                    }
                }
                Instr::Dup { ty, extra } => {
                    let mut want = (*extra as usize + 1) * size(*ty);
                    let mut start = self.stack.len();
                    while want > 0 {
                        if start == 0 {
                            return Err(self.err("dup reads past the bottom of the stack"));
                        }
                        start -= 1;
                        want = want.saturating_sub(size(self.stack[start].ty));
                    }
                    let copy: Vec<Item> = self.stack[start..].to_vec();
                    self.stack.extend(copy);
                }
                Instr::Conv { to, .. } => {
                    let mut it = self.pop()?;
                    if *to == Type::Bool {
                        it.v = Value::bool(it.v.truthy());
                    }
                    it.ty = *to;
                    self.stack.push(it);
                }
                Instr::Bin { op, a, b } => {
                    let y = self.pop_v()?;
                    let x = self.pop_v()?;
                    let r = self.binary(*op, &x, &y)?;
                    self.push(r, wider(*a, *b));
                }
                Instr::Neg(t) => {
                    let v = self.pop_v()?;
                    let r = self.real(&v)?;
                    self.push(Value::Real(-r), *t);
                }
                Instr::Not(t) => {
                    let v = self.pop_v()?;
                    let r = if *t == Type::Bool {
                        Value::bool(!v.truthy())
                    } else {
                        Value::Real(!(self.real(&v)? as i64) as f64)
                    };
                    self.push(r, *t);
                }
                Instr::Cmp { cmp, .. } => {
                    let y = self.pop_v()?;
                    let x = self.pop_v()?;
                    let r = self.compare(*cmp, &x, &y)?;
                    self.push(Value::bool(r), Type::Bool);
                }
                Instr::B(_) => {
                    self.jump();
                    continue;
                }
                Instr::Bt(_) | Instr::Bf(_) => {
                    let v = self.pop_v()?.truthy();
                    if v == matches!(instr, Instr::Bt(_)) {
                        self.jump();
                        continue;
                    }
                }
                Instr::PushEnv(_) => {
                    let target = self.target_from_stack()?;
                    let list = self.targets(target);
                    let saved = self.ctx;
                    let to_popenv = matches!(
                        code.instrs.get(code.targets[self.pc] as usize),
                        Some(Instr::PopEnv(_))
                    );
                    if list.is_empty() {
                        if to_popenv {
                            self.envs.push(Env {
                                list,
                                index: 0,
                                saved,
                            });
                        }
                        self.jump();
                        continue;
                    }
                    self.ctx = Ctx {
                        self_id: list[0],
                        other_id: saved.self_id,
                    };
                    self.envs.push(Env {
                        list,
                        index: 0,
                        saved,
                    });
                }
                Instr::PopEnv(next) => {
                    let Some(env) = self.envs.last_mut() else {
                        return Err(self.err("popenv with no with block"));
                    };
                    if next.is_some() {
                        env.index += 1;
                        if env.index < env.list.len() {
                            let id = env.list[env.index];
                            self.ctx.self_id = id;
                            self.jump();
                            continue;
                        }
                    }
                    let env = self
                        .envs
                        .pop()
                        .ok_or_else(|| self.err("popenv with no with block"))?;
                    self.ctx = env.saved;
                }
                Instr::Call { func, argc } => {
                    let mut args = Vec::with_capacity(*argc as usize);
                    for _ in 0..*argc {
                        args.push(self.pop_v()?);
                    }
                    let f = prog
                        .funcs
                        .get(*func)
                        .ok_or_else(|| self.err("unknown function"))?;
                    let r = match f {
                        Func::Script(c) => run(self.host, *c, self.ctx, args)?,
                        Func::Builtin(name) => self
                            .host
                            .call(self.ctx, name, &args)
                            .map_err(|e| self.err(format!("{name}: {e}")))?,
                    };
                    self.push(r, Type::Var);
                }
                Instr::Ret(_) => return self.pop_v(),
                Instr::Exit => return Ok(Value::Real(0.0)),
                Instr::Popz(_) => {
                    self.pop()?;
                }
                // Break opcodes are debug checks in GameMaker 1.4.
                Instr::Break(_) => {}
            }
            self.pc += 1;
        }
        Ok(Value::Real(0.0))
    }
}
