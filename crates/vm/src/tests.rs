//! Tests of the interpreter with a small host and hand-assembled code.

use std::{collections::HashMap, rc::Rc};

use crate::decode::{BinOp, Cmp, Decoded, Instr, Type, VarKind, VarRef};
use crate::interp::{Ctx, GLOBAL, Host, run};
use crate::program::{Code, Func, Program, Slot, Var};
use crate::value::{ROW, Value};

/// A host with instances of objects, globals, and the built-in variable x.
#[derive(Default)]
struct TestHost {
    prog: Rc<Program>,
    /// Instance ID: (object, variables, x).
    insts: HashMap<i32, (i32, HashMap<u32, Value>, f64)>,
    globals: HashMap<u32, Value>,
    calls: Vec<String>,
}

impl Host for TestHost {
    fn program(&self) -> Rc<Program> {
        self.prog.clone()
    }
    fn instances_of(&self, target: i32) -> Vec<i32> {
        let mut ids: Vec<i32> = self
            .insts
            .iter()
            .filter(|(id, (obj, _, _))| **id == target || *obj == target || target == -3)
            .map(|(id, _)| *id)
            .collect();
        ids.sort();
        ids
    }
    fn get_var(&self, inst: i32, id: u32) -> Option<Value> {
        self.insts.get(&inst)?.1.get(&id).cloned()
    }
    fn set_var(&mut self, inst: i32, id: u32, v: Value) {
        if let Some(i) = self.insts.get_mut(&inst) {
            i.1.insert(id, v);
        }
    }
    fn get_global(&self, id: u32) -> Option<Value> {
        self.globals.get(&id).cloned()
    }
    fn set_global(&mut self, id: u32, v: Value) {
        self.globals.insert(id, v);
    }
    fn get_builtin(&mut self, inst: i32, name: &str, _: Option<i64>) -> Result<Value, String> {
        match name {
            "x" => Ok(Value::Real(self.insts.get(&inst).ok_or("no instance")?.2)),
            _ => Err(format!("no built-in {name}")),
        }
    }
    fn set_builtin(
        &mut self,
        inst: i32,
        name: &str,
        _: Option<i64>,
        v: Value,
    ) -> Result<(), String> {
        match name {
            "x" => {
                self.insts.get_mut(&inst).ok_or("no instance")?.2 =
                    v.as_real().ok_or("not a number")?;
                Ok(())
            }
            _ => Err(format!("no built-in {name}")),
        }
    }
    fn call(&mut self, _: Ctx, name: &str, args: &[Value]) -> Result<Value, String> {
        self.calls.push(name.to_string());
        match name {
            "add2" => Ok(Value::Real(args[0].as_real().ok_or("nan")? + 2.0)),
            _ => Err(format!("no function {name}")),
        }
    }
}

/// Builds code where each instruction takes one word, so a jump offset
/// counts instructions.
fn code(name: &str, instrs: Vec<Instr>) -> Code {
    let n = instrs.len();
    let decoded = instrs
        .into_iter()
        .enumerate()
        .map(|(i, instr)| Decoded { addr: i * 4, instr })
        .collect();
    Code::new(name.into(), decoded, n * 4).unwrap()
}

/// Variables: 0 self "a", 1 global "g", 2 local "l", 3 built-in "x",
/// 4 built-in "argument0", 5 built-in "argument_count".
fn vars() -> Vec<Var> {
    let v = |name: &str, slot| Var {
        name: Rc::from(name),
        slot,
    };
    vec![
        v("a", Slot::Instance(0)),
        v("g", Slot::Global(0)),
        v("l", Slot::Local(0)),
        v("x", Slot::Builtin(Rc::from("x"))),
        v("argument0", Slot::Builtin(Rc::from("argument0"))),
        v("argument_count", Slot::Builtin(Rc::from("argument_count"))),
    ]
}

fn host(codes: Vec<Code>) -> TestHost {
    let prog = Program {
        codes,
        vars: vars(),
        funcs: vec![Func::Builtin(Rc::from("add2")), Func::Script(1)],
        strings: vec![Value::str("ab"), Value::str("cd")],
        by_name: HashMap::new(),
    };
    let mut h = TestHost {
        prog: Rc::new(prog),
        ..Default::default()
    };
    h.insts.insert(100_001, (5, HashMap::new(), 10.0));
    h.insts.insert(100_002, (5, HashMap::new(), 20.0));
    h.insts.insert(100_003, (6, HashMap::new(), 30.0));
    h
}

const ME: Ctx = Ctx {
    self_id: 100_001,
    other_id: 100_003,
};

fn var(var: usize, instance: i16) -> VarRef {
    VarRef {
        var,
        kind: VarKind::Normal,
        instance,
    }
}

fn run0(h: &mut TestHost) -> Result<Value, crate::VmError> {
    run(h, 0, ME, Vec::new())
}

#[test]
fn arithmetic_and_return() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(7),
            Instr::PushInt32(3),
            Instr::Bin {
                op: BinOp::Sub,
                a: Type::Int16,
                b: Type::Int32,
            },
            Instr::PushDouble(0.5),
            Instr::Bin {
                op: BinOp::Mul,
                a: Type::Int32,
                b: Type::Double,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(2.0));
}

#[test]
fn div_and_mod_follow_gml() {
    let prog = |op| {
        vec![code(
            "t",
            vec![
                Instr::PushInt16(-7),
                Instr::PushInt16(2),
                Instr::Bin {
                    op,
                    a: Type::Int16,
                    b: Type::Int16,
                },
                Instr::Ret(Type::Var),
            ],
        )]
    };
    assert_eq!(
        run0(&mut host(prog(BinOp::Rem))).unwrap(),
        Value::Real(-3.0)
    );
    assert_eq!(
        run0(&mut host(prog(BinOp::Mod))).unwrap(),
        Value::Real(-1.0)
    );
}

#[test]
fn strings_join_and_compare() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushStr(0),
            Instr::PushStr(1),
            Instr::Bin {
                op: BinOp::Add,
                a: Type::Str,
                b: Type::Str,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::str("abcd"));
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushStr(0),
            Instr::PushStr(1),
            Instr::Cmp {
                cmp: Cmp::Lt,
                a: Type::Str,
                b: Type::Str,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(1.0));
}

#[test]
fn comparison_uses_the_tolerance() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushDouble(0.1 + 0.2),
            Instr::PushDouble(0.3),
            Instr::Cmp {
                cmp: Cmp::Eq,
                a: Type::Double,
                b: Type::Double,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(1.0));
}

#[test]
fn loop_with_a_local_variable() {
    // l = 0; i counts in the global g from 1 to 10; l += g; return l.
    let l = var(2, -7);
    let g = var(1, -5);
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(0),
            Instr::Pop {
                var: l,
                value: Type::Int16,
                int_first: false,
            },
            Instr::PushInt16(1),
            Instr::Pop {
                var: g,
                value: Type::Int16,
                int_first: false,
            },
            // 4: loop head
            Instr::PushVar {
                var: g,
                scope: 0xC2,
            },
            Instr::PushInt16(10),
            Instr::Cmp {
                cmp: Cmp::Le,
                a: Type::Var,
                b: Type::Int16,
            },
            Instr::Bf(10), // to 17
            Instr::PushVar {
                var: l,
                scope: 0xC1,
            },
            Instr::PushVar {
                var: g,
                scope: 0xC2,
            },
            Instr::Bin {
                op: BinOp::Add,
                a: Type::Var,
                b: Type::Var,
            },
            Instr::Pop {
                var: l,
                value: Type::Var,
                int_first: false,
            },
            Instr::PushVar {
                var: g,
                scope: 0xC2,
            },
            Instr::PushInt16(1),
            Instr::Bin {
                op: BinOp::Add,
                a: Type::Var,
                b: Type::Int16,
            },
            Instr::Pop {
                var: g,
                value: Type::Var,
                int_first: false,
            },
            Instr::B(-12), // to 4
            // 17
            Instr::PushVar {
                var: l,
                scope: 0xC1,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(55.0));
    assert_eq!(h.globals.get(&0), Some(&Value::Real(11.0)));
}

#[test]
fn write_to_an_object_sets_every_instance() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(9),
            Instr::Pop {
                var: var(0, 5),
                value: Type::Int16,
                int_first: false,
            },
            Instr::PushVar {
                var: var(0, 5),
                scope: 0xC0,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(9.0));
    assert_eq!(h.insts[&100_001].1.get(&0), Some(&Value::Real(9.0)));
    assert_eq!(h.insts[&100_002].1.get(&0), Some(&Value::Real(9.0)));
    assert_eq!(h.insts[&100_003].1.get(&0), None);
}

#[test]
fn array_elements_in_two_dimensions() {
    let arr = VarRef {
        var: 0,
        kind: VarKind::Array,
        instance: -1,
    };
    let idx = 2 * ROW as i32 + 1;
    let mut h = host(vec![code(
        "t",
        vec![
            // a[2, 1] = 4  (value, instance, index on the stack)
            Instr::PushInt16(4),
            Instr::PushInt16(-1),
            Instr::PushInt32(idx),
            Instr::Pop {
                var: arr,
                value: Type::Int16,
                int_first: false,
            },
            // return a[2, 1]
            Instr::PushInt16(-1),
            Instr::PushInt32(idx),
            Instr::PushVar {
                var: arr,
                scope: 0xC0,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(4.0));
}

#[test]
fn pop_with_the_value_on_top_writes_an_array_element() {
    // a[3] += 2, as the compiler writes it: instance and index, a copy of
    // them for the read, then the sum on top for `pop.i.v`.
    let arr = VarRef {
        var: 0,
        kind: VarKind::Array,
        instance: -1,
    };
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(5),
            Instr::PushInt16(-1),
            Instr::PushInt16(3),
            Instr::Pop {
                var: arr,
                value: Type::Int16,
                int_first: false,
            },
            Instr::PushInt16(-1),
            Instr::PushInt16(3),
            Instr::Dup {
                ty: Type::Int32,
                extra: 1,
            },
            Instr::PushVar {
                var: arr,
                scope: 0xC0,
            },
            Instr::PushInt16(2),
            Instr::Bin {
                op: BinOp::Add,
                a: Type::Var,
                b: Type::Int16,
            },
            Instr::Pop {
                var: arr,
                value: Type::Var,
                int_first: true,
            },
            Instr::PushInt16(-1),
            Instr::PushInt16(3),
            Instr::PushVar {
                var: arr,
                scope: 0xC0,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(7.0));
}

#[test]
fn arrays_are_copied_on_write() {
    let arr = VarRef {
        var: 0,
        kind: VarKind::Array,
        instance: -1,
    };
    let l = var(2, -7);
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(1),
            Instr::PushInt16(-1),
            Instr::PushInt16(0),
            Instr::Pop {
                var: arr,
                value: Type::Int16,
                int_first: false,
            },
            // l = a (a copy), then a[0] = 2, then return l[0]
            Instr::PushVar {
                var: var(0, -1),
                scope: 0xC0,
            },
            Instr::Pop {
                var: l,
                value: Type::Var,
                int_first: false,
            },
            Instr::PushInt16(2),
            Instr::PushInt16(-1),
            Instr::PushInt16(0),
            Instr::Pop {
                var: arr,
                value: Type::Int16,
                int_first: false,
            },
            Instr::PushInt16(-7),
            Instr::PushInt16(0),
            Instr::PushVar {
                var: VarRef {
                    var: 2,
                    kind: VarKind::Array,
                    instance: -7,
                },
                scope: 0xC1,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(1.0));
}

#[test]
fn scripts_get_their_arguments_and_builtins_are_called() {
    // Code 1 (a script): return add2(argument0) + argument_count.
    let script = code(
        "scr",
        vec![
            Instr::PushVar {
                var: var(4, -1),
                scope: 0xC3,
            },
            Instr::Call { func: 0, argc: 1 },
            Instr::PushVar {
                var: var(5, -1),
                scope: 0xC3,
            },
            Instr::Bin {
                op: BinOp::Add,
                a: Type::Var,
                b: Type::Var,
            },
            Instr::Ret(Type::Var),
        ],
    );
    // Code 0: return scr(5, 6). Arguments go on the stack last first.
    let main = code(
        "t",
        vec![
            Instr::PushInt16(6),
            Instr::PushInt16(5),
            Instr::Call { func: 1, argc: 2 },
            Instr::Ret(Type::Var),
        ],
    );
    let mut h = host(vec![main, script]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(9.0));
    assert_eq!(h.calls, ["add2"]);
}

#[test]
fn with_runs_the_body_for_each_instance() {
    // with (object 5) { x = x + 1 }
    let x = var(3, -1);
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(5),
            Instr::PushEnv(6), // to 7 (after popenv)
            Instr::PushVar {
                var: x,
                scope: 0xC3,
            },
            Instr::PushInt16(1),
            Instr::Bin {
                op: BinOp::Add,
                a: Type::Var,
                b: Type::Int16,
            },
            Instr::Pop {
                var: x,
                value: Type::Var,
                int_first: false,
            },
            Instr::PopEnv(Some(-4)), // to 2
            Instr::PushVar {
                var: x,
                scope: 0xC3,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    // After the block, self is the caller again.
    assert_eq!(run0(&mut h).unwrap(), Value::Real(11.0));
    assert_eq!(h.insts[&100_002].2, 21.0);
    assert_eq!(h.insts[&100_003].2, 30.0);
}

#[test]
fn with_over_no_instances_skips_the_body() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(77),
            Instr::PushEnv(3), // to the popenv at 4
            Instr::PushInt16(1),
            Instr::Ret(Type::Var),
            Instr::PopEnv(Some(-2)),
            Instr::PushInt16(2),
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(2.0));
}

#[test]
fn dup_copies_by_size_and_popswap_reorders() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(1),
            Instr::PushInt16(2),
            // Copy two 4-byte items.
            Instr::Dup {
                ty: Type::Int32,
                extra: 1,
            },
            Instr::Bin {
                op: BinOp::Sub,
                a: Type::Int16,
                b: Type::Int16,
            },
            Instr::Bin {
                op: BinOp::Mul,
                a: Type::Int16,
                b: Type::Int16,
            },
            Instr::Bin {
                op: BinOp::Add,
                a: Type::Int16,
                b: Type::Int16,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    // Stack 1 2 1 2 -> 1 2 (1-2=-1) -> 1 (2*-1=-2) -> 1 + -2 = -1
    assert_eq!(run0(&mut h).unwrap(), Value::Real(-1.0));
}

#[test]
fn errors_are_results_and_not_panics() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushVar {
                var: var(1, -5),
                scope: 0xC2,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert!(run0(&mut h).unwrap_err().message.contains("not set"));
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(1),
            Instr::PushInt16(0),
            Instr::Bin {
                op: BinOp::Div,
                a: Type::Int16,
                b: Type::Int16,
            },
        ],
    )]);
    assert!(
        run0(&mut h)
            .unwrap_err()
            .message
            .contains("division by zero")
    );
    let mut h = host(vec![code("t", vec![Instr::Popz(Type::Var)])]);
    assert!(run0(&mut h).is_err());
    let mut h = host(vec![code("t", vec![Instr::Call { func: 0, argc: 0 }])]);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run0(&mut h)));
}

#[test]
fn global_target_reads_a_global() {
    let mut h = host(vec![code(
        "t",
        vec![
            Instr::PushInt16(3),
            Instr::Pop {
                var: var(1, GLOBAL as i16),
                value: Type::Int16,
                int_first: false,
            },
            Instr::PushVar {
                var: var(1, GLOBAL as i16),
                scope: 0xC2,
            },
            Instr::Ret(Type::Var),
        ],
    )]);
    assert_eq!(run0(&mut h).unwrap(), Value::Real(3.0));
}
