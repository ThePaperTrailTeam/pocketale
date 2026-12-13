//! Tests of the runtime on a small game that each test builds in code.

use std::{collections::HashMap, rc::Rc};

use pocketale_gmdata::world::{Event, NO_PARENT, Object, RoomData, RoomInstance};
use pocketale_vm::{
    Code, Func, Program, Slot, Value, Var,
    decode::{BinOp, Decoded, Instr, Type, VarKind, VarRef},
};

use crate::{Game, GameData, draw::DrawCmd, game::ev};

fn code(name: &str, instrs: Vec<Instr>) -> Code {
    let n = instrs.len();
    let d = instrs
        .into_iter()
        .enumerate()
        .map(|(i, instr)| Decoded { addr: i * 4, instr })
        .collect();
    Code::new(name.into(), d, n * 4).unwrap()
}

fn var(v: usize) -> VarRef {
    VarRef {
        var: v,
        kind: VarKind::Normal,
        instance: -1,
    }
}

fn alarm(v: usize, i: i32) -> Vec<Instr> {
    // alarm[i] = value already on the stack
    vec![
        Instr::PushInt16(-1),
        Instr::PushInt16(i as i16),
        Instr::Pop {
            var: VarRef {
                var: v,
                kind: VarKind::Array,
                instance: -1,
            },
            value: Type::Int16,
            int_first: false,
        },
    ]
}

/// Variables: 0 self "hits", 1 built-in "x", 2 built-in "alarm".
/// Functions: 0 "room_goto_next", 1 "no_such_function", 2 "instance_create".
/// Codes: 0 create (hits = 0, alarm[0] = 2), 1 alarm 0 (hits += 1),
/// 2 step (x += 1), 3 calls the missing function, 4 goes to the next room.
fn game() -> Game {
    let mut create = vec![
        Instr::PushInt16(0),
        Instr::Pop {
            var: var(0),
            value: Type::Int16,
            int_first: false,
        },
        Instr::PushInt16(2),
    ];
    create.extend(alarm(2, 0));
    let codes = vec![
        code("create", create),
        code(
            "alarm",
            vec![
                Instr::PushVar {
                    var: var(0),
                    scope: 0xC0,
                },
                Instr::PushInt16(1),
                Instr::Bin {
                    op: BinOp::Add,
                    a: Type::Var,
                    b: Type::Int16,
                },
                Instr::Pop {
                    var: var(0),
                    value: Type::Var,
                    int_first: false,
                },
            ],
        ),
        code(
            "step",
            vec![
                Instr::PushVar {
                    var: var(1),
                    scope: 0xC3,
                },
                Instr::PushInt16(1),
                Instr::Bin {
                    op: BinOp::Add,
                    a: Type::Var,
                    b: Type::Int16,
                },
                Instr::Pop {
                    var: var(1),
                    value: Type::Var,
                    int_first: false,
                },
            ],
        ),
        code(
            "missing",
            vec![Instr::Call { func: 1, argc: 0 }, Instr::Popz(Type::Var)],
        ),
        code(
            "next",
            vec![Instr::Call { func: 0, argc: 0 }, Instr::Popz(Type::Var)],
        ),
    ];
    let program = Program {
        codes,
        vars: vec![
            Var {
                name: Rc::from("hits"),
                slot: Slot::Instance(0),
            },
            Var {
                name: Rc::from("x"),
                slot: Slot::Builtin(Rc::from("x")),
            },
            Var {
                name: Rc::from("alarm"),
                slot: Slot::Builtin(Rc::from("alarm")),
            },
        ],
        funcs: vec![
            Func::Builtin(Rc::from("room_goto_next")),
            Func::Builtin(Rc::from("no_such_function")),
            Func::Builtin(Rc::from("instance_create")),
        ],
        strings: Vec::new(),
        by_name: HashMap::new(),
    };
    let ev_of = |sub: u32, c: i32| Event {
        subtype: sub,
        codes: vec![c],
    };
    let mut events = vec![Vec::new(); 13];
    events[ev::CREATE] = vec![ev_of(0, 0)];
    events[ev::ALARM] = vec![ev_of(0, 1)];
    events[ev::STEP] = vec![ev_of(ev::STEP_NORMAL, 2)];
    let obj = Object {
        name: "obj_a".into(),
        sprite: -1,
        visible: true,
        solid: false,
        depth: 0,
        persistent: false,
        parent: NO_PARENT,
        mask: -1,
        events,
    };
    // obj_b is a child of obj_a with no events of its own.
    let child = Object {
        name: "obj_b".into(),
        parent: 0,
        events: vec![Vec::new(); 13],
        ..obj.clone()
    };
    let room = |inst: Option<(i32, u32)>| RoomData {
        name: "room".into(),
        caption: String::new(),
        width: 320,
        height: 240,
        speed: 30,
        persistent: false,
        background_color: 0,
        draw_background_color: false,
        creation_code: -1,
        flags: 0,
        backgrounds: Vec::new(),
        views: Vec::new(),
        instances: inst
            .into_iter()
            .map(|(object, id)| RoomInstance {
                x: 10,
                y: 20,
                object,
                id,
                creation_code: -1,
                scale: [1.0, 1.0],
                color: 0xFFFF_FFFF,
                rotation: 0.0,
            })
            .collect(),
        tiles: Vec::new(),
    };
    Game::new(GameData {
        program: Rc::new(program),
        objects: vec![obj, child],
        rooms: vec![room(Some((0, 100_001))), room(Some((1, 100_002)))],
        sprites: Vec::new(),
        backgrounds: Vec::new(),
        fonts: Vec::new(),
        sounds: Vec::new(),
        sound_len: Vec::new(),
        scripts: Vec::new(),
        background_size: Vec::new(),
        paths: Vec::new(),
    })
}

fn hits(g: &Game, id: i32) -> Option<Value> {
    g.inst(id)?.vars.get(&0).cloned()
}

#[test]
fn room_start_runs_create_and_alarms_fire_after_their_steps() {
    let mut g = game();
    g.start();
    assert_eq!(hits(&g, 100_001), Some(Value::Real(0.0)));
    g.step();
    assert_eq!(hits(&g, 100_001), Some(Value::Real(0.0)));
    g.step();
    assert_eq!(hits(&g, 100_001), Some(Value::Real(1.0)));
    g.step();
    assert_eq!(
        hits(&g, 100_001),
        Some(Value::Real(1.0)),
        "an alarm fires one time"
    );
    assert_eq!(
        g.inst(100_001).unwrap().x,
        13.0,
        "the step event runs every frame"
    );
    assert!(g.errors.is_empty(), "{:?}", g.errors);
}

#[test]
fn a_child_object_uses_the_events_of_its_parent() {
    let mut g = game();
    g.start();
    g.pending_room = Some(1);
    g.step();
    assert_eq!(g.room, 1);
    assert!(
        g.inst(100_001).is_none(),
        "a non-persistent instance stays behind"
    );
    assert_eq!(
        hits(&g, 100_002),
        Some(Value::Real(0.0)),
        "the child ran the parent Create event"
    );
}

#[test]
fn a_missing_function_is_counted_and_the_game_goes_on() {
    let mut g = game();
    g.start();
    g.run_codes(
        &[3, 3],
        pocketale_vm::Ctx {
            self_id: 100_001,
            other_id: 100_001,
        },
    );
    assert_eq!(g.missing.get("no_such_function"), Some(&2));
    assert!(g.errors.is_empty());
}

#[test]
fn room_goto_next_changes_the_room_at_the_end_of_the_frame() {
    let mut g = game();
    g.start();
    g.run_codes(
        &[4],
        pocketale_vm::Ctx {
            self_id: 100_001,
            other_id: 100_001,
        },
    );
    assert_eq!(g.room, 0);
    g.step();
    assert_eq!(g.room, 1);
}

#[test]
fn instances_made_at_run_time_get_new_ids_and_run_create() {
    let mut g = game();
    g.start();
    let id = g.create(1.0, 2.0, 0);
    assert!(id > 100_001);
    assert_eq!(hits(&g, id), Some(Value::Real(0.0)));
    g.destroy(id);
    assert!(g.inst(id).is_none());
}

#[test]
fn platform_queries_return_strings() {
    let mut g = game();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let lang = crate::builtins::call(&mut g, ctx, "os_get_language", &[])
        .unwrap()
        .unwrap();
    let region = crate::builtins::call(&mut g, ctx, "os_get_region", &[])
        .unwrap()
        .unwrap();
    assert!(matches!(lang, Value::Str(_)));
    assert!(matches!(region, Value::Str(_)));
}

#[test]
fn surface_size_is_the_window_size() {
    let mut g = game();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let w = crate::builtins::call(&mut g, ctx, "surface_get_width", &[Value::Real(-1.0)])
        .unwrap()
        .unwrap();
    assert_eq!(w, Value::Real(640.0));
    let e = crate::builtins::call(
        &mut g,
        ctx,
        "variable_global_exists",
        &[Value::str("nothing")],
    )
    .unwrap()
    .unwrap();
    assert_eq!(e, Value::Real(0.0));
}

#[test]
fn a_room_with_no_views_gives_views_of_the_room_size() {
    let mut g = game();
    g.start();
    assert_eq!(g.state.room.views[0].view, [0.0, 0.0, 320.0, 240.0]);
    assert!(!g.state.room.view_enabled);
    assert!(g.state.room.shown_view().is_none());
}

#[test]
fn a_destroyed_instance_keeps_its_variables_until_the_frame_ends() {
    let mut g = game();
    g.start();
    let id = g.create(0.0, 0.0, 0);
    g.destroy(id);
    assert!(crate::vars::set(&mut g, id, "x", None, Value::Real(5.0)).is_ok());
    assert_eq!(
        crate::vars::get(&mut g, id, "x", None),
        Ok(Value::Real(5.0))
    );
    g.step();
    assert!(
        crate::vars::get(&mut g, id, "x", None).is_err(),
        "the frame end removes it"
    );
}

#[test]
fn the_room_colour_comes_first_and_tiles_follow_their_depth() {
    use pocketale_gmdata::world::Tile;
    let mut g = game();
    let tile = |depth: i32, x: i32| Tile {
        x,
        y: 0,
        background: 0,
        src: [0, 0],
        size: [8, 8],
        depth,
        id: 0,
        scale: [1.0, 1.0],
        color: 0xFFFF_FFFF,
    };
    g.data.rooms[0].draw_background_color = true;
    g.data.rooms[0].background_color = 0x00_0080;
    g.data.rooms[0].tiles = vec![tile(-5, 1), tile(10, 2)];
    g.start();
    g.step();
    assert_eq!(
        g.draw[0],
        DrawCmd::Clear {
            colour: 0x80,
            alpha: 1.0
        }
    );
    let xs: Vec<f64> = g
        .draw
        .iter()
        .filter_map(|c| match c {
            DrawCmd::BackgroundPart { x, .. } => Some(*x),
            _ => None,
        })
        .collect();
    assert_eq!(xs, [2.0, 1.0], "the tile with the larger depth draws first");
}

#[test]
fn a_played_sound_ends_after_its_length_in_frames() {
    let mut g = game();
    g.data.sound_len = vec![Some(0.1)];
    g.start();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let call = |g: &mut Game, name: &str, args: &[Value]| {
        crate::builtins::call(g, ctx, name, args).unwrap().unwrap()
    };
    let voice = call(
        &mut g,
        "audio_play_sound",
        &[Value::Real(0.0), Value::Real(1.0), Value::Real(0.0)],
    );
    assert_eq!(
        call(&mut g, "audio_is_playing", std::slice::from_ref(&voice)),
        Value::Real(1.0)
    );
    // At 30 frames in one second, 0.1 s is 3 frames.
    for _ in 0..2 {
        g.step();
    }
    assert_eq!(
        call(&mut g, "audio_is_playing", std::slice::from_ref(&voice)),
        Value::Real(1.0)
    );
    g.step();
    assert_eq!(call(&mut g, "audio_is_playing", &[voice]), Value::Real(0.0));
}

#[test]
fn view_and_background_variables_read_back_what_the_game_wrote() {
    let mut g = game();
    g.start();
    crate::vars::set(
        &mut g,
        pocketale_vm::interp::GLOBAL,
        "view_xview",
        Some(1),
        Value::Real(40.0),
    )
    .unwrap();
    crate::vars::set(
        &mut g,
        pocketale_vm::interp::GLOBAL,
        "view_object",
        Some(0),
        Value::Real(7.0),
    )
    .unwrap();
    crate::vars::set(
        &mut g,
        pocketale_vm::interp::GLOBAL,
        "background_x",
        Some(2),
        Value::Real(-5.5),
    )
    .unwrap();
    crate::vars::set(
        &mut g,
        pocketale_vm::interp::GLOBAL,
        "background_visible",
        Some(2),
        Value::Real(1.0),
    )
    .unwrap();
    crate::vars::set(
        &mut g,
        pocketale_vm::interp::GLOBAL,
        "background_colour",
        None,
        Value::Real(255.0),
    )
    .unwrap();
    crate::vars::set(
        &mut g,
        pocketale_vm::interp::GLOBAL,
        "room_speed",
        None,
        Value::Real(60.0),
    )
    .unwrap();
    let get =
        |g: &mut Game, n: &str, i| crate::vars::get(g, pocketale_vm::interp::GLOBAL, n, i).unwrap();
    assert_eq!(get(&mut g, "view_xview", Some(1)), Value::Real(40.0));
    assert_eq!(get(&mut g, "view_xview", Some(0)), Value::Real(0.0));
    assert_eq!(get(&mut g, "view_object", Some(0)), Value::Real(7.0));
    assert_eq!(get(&mut g, "background_x", Some(2)), Value::Real(-5.5));
    assert_eq!(get(&mut g, "background_visible", Some(2)), Value::Real(1.0));
    assert_eq!(get(&mut g, "background_color", None), Value::Real(255.0));
    assert_eq!(get(&mut g, "room_speed", None), Value::Real(60.0));
    assert!(g.state.room.backgrounds[2].visible);
}

#[test]
fn a_view_follows_its_object_inside_the_borders_and_the_room() {
    let mut g = game();
    g.start();
    g.state.room.view_enabled = true;
    let v = &mut g.state.room.views[0];
    v.visible = true;
    v.view = [0.0, 0.0, 100.0, 100.0];
    v.object = 0;
    v.hborder = 20.0;
    v.vborder = 20.0;
    v.hspeed = -1.0;
    v.vspeed = -1.0;
    let id = g.instances[0].id;
    let place = |g: &mut Game, x: f64, y: f64| {
        let i = g.inst_mut(id).unwrap();
        i.x = x;
        i.y = y;
    };
    place(&mut g, 200.0, 50.0);
    g.step();
    // The step event can move the instance, so the test reads its place.
    let x = g.inst(id).unwrap().x;
    assert_eq!(&g.state.room.views[0].view[..2], &[x + 20.0 - 100.0, 0.0]);
    // The room is 320 wide, so the view stops at 220.
    place(&mut g, 315.0, 50.0);
    g.step();
    assert_eq!(g.state.room.views[0].view[0], 220.0);
    // With a speed limit, the view moves 5 pixels in one frame.
    g.state.room.views[0].hspeed = 5.0;
    place(&mut g, 10.0, 50.0);
    g.step();
    assert_eq!(g.state.room.views[0].view[0], 215.0);
}

#[test]
fn a_background_scrolls_by_its_speed_and_draws_from_the_room_state() {
    let mut g = game();
    g.start();
    let b = &mut g.state.room.backgrounds[0];
    b.visible = true;
    b.index = 0;
    b.hspeed = 2.0;
    b.htiled = true;
    g.step();
    g.step();
    assert_eq!(g.state.room.backgrounds[0].x, 4.0);
    assert!(g.draw.iter().any(|c| matches!(
        c,
        DrawCmd::Background {
            background: 0,
            tiled: [true, false],
            ..
        }
    )));
}

#[test]
fn the_previous_position_is_the_position_at_the_start_of_the_frame() {
    let mut g = game();
    g.start();
    let id = g.instances[0].id;
    {
        let i = g.inst_mut(id).unwrap();
        i.x = 50.0;
        i.hspeed = 3.0;
    }
    g.step();
    let i = g.inst(id).unwrap();
    assert_eq!(i.xprevious, 50.0);
    assert!(i.x >= 53.0);
}

/// A 4 by 4 sprite whose mask is the lower left triangle, with the origin
/// at the top left.
fn triangle_sprite() -> pocketale_gmdata::graphics::Sprite {
    pocketale_gmdata::graphics::Sprite {
        name: "spr_tri".into(),
        width: 4,
        height: 4,
        margins: [0, 3, 3, 0],
        bbox_mode: 0,
        origin_x: 0,
        origin_y: 0,
        frames: vec![0],
        special: false,
        sep_masks: 0,
        // Row y has the pixels 0..=y.
        masks: vec![vec![0b1000_0000, 0b1100_0000, 0b1110_0000, 0b1111_0000]],
    }
}

#[test]
fn masks_decide_collisions_inside_the_bounding_boxes() {
    let mut g = game();
    g.data.sprites = vec![triangle_sprite()];
    g.start();
    let a = g.instances[0].id;
    let b = g.create(0.0, 0.0, 0);
    for (id, x, y) in [(a, 0.0, 0.0), (b, 3.0, -2.0)] {
        let i = g.inst_mut(id).unwrap();
        i.sprite_index = 0.0;
        (i.x, i.y) = (x, y);
    }
    // The boxes overlap at x 3, y 0..=1. The triangle of a has pixel
    // (3, 3) only in column 3, so the masks do not meet.
    assert!(!crate::collide::instances(&g, a, b));
    // Lower b, so its triangle meets the bottom row of a.
    g.inst_mut(b).unwrap().y = 3.0;
    assert!(crate::collide::instances(&g, a, b));
    // A point in the empty corner of the triangle.
    assert!(crate::collide::point(&g, a, 3.5, 0.5, false));
    assert!(!crate::collide::point(&g, a, 3.5, 0.5, true));
    assert!(crate::collide::point(&g, a, 0.5, 3.5, true));
    // A scale of 2 makes the triangle 8 pixels wide.
    g.inst_mut(a).unwrap().image_xscale = 2.0;
    assert_eq!(crate::collide::bbox(&g, a), [0.0, 0.0, 7.0, 3.0]);
    assert!(crate::collide::point(&g, a, 7.5, 3.5, true));
    assert!(!crate::collide::point(&g, a, 7.5, 2.5, true));
}

#[test]
fn a_collision_event_runs_and_a_solid_other_puts_the_instance_back() {
    let mut g = game();
    // obj_a gets a collision event with obj_b that adds 1 to hits.
    g.data.objects[0].events[ev::COLLISION] = vec![Event {
        subtype: 1,
        codes: vec![1],
    }];
    g.start();
    let a = 100_001;
    let b = g.create(10.0, 20.0, 1);
    g.step();
    // Both moved 1 to the right in their step events and still meet.
    assert_eq!(hits(&g, a), Some(Value::Real(1.0)));
    assert_eq!(g.inst(a).unwrap().x, 11.0);
    // Now b is solid: a goes back to its place at the start of the frame.
    g.inst_mut(b).unwrap().solid = true;
    g.step();
    // The alarm of the create event also adds 1 in this frame.
    assert_eq!(hits(&g, a), Some(Value::Real(3.0)));
    assert_eq!(g.inst(a).unwrap().x, 11.0);
    assert_eq!(g.inst(b).unwrap().x, 12.0);
}

#[test]
fn hsv_colours_and_shapes_make_draw_commands() {
    let mut g = game();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let mut call = |name: &str, args: &[f64]| {
        let a: Vec<Value> = args.iter().map(|&v| Value::Real(v)).collect();
        crate::builtins::call(&mut g, ctx, name, &a)
            .unwrap()
            .unwrap()
    };
    assert_eq!(
        call("make_color_hsv", &[0.0, 255.0, 255.0]),
        Value::Real(255.0)
    );
    assert_eq!(
        call("make_color_hsv", &[0.0, 0.0, 255.0]),
        Value::Real(16_777_215.0)
    );
    // A third of the way round is green: 255 * 256.
    assert_eq!(
        call("make_color_hsv", &[85.0, 255.0, 255.0]),
        Value::Real(65_280.0)
    );
    call("draw_triangle", &[0.0, 0.0, 4.0, 0.0, 0.0, 4.0, 0.0]);
    call("draw_line_color", &[0.0, 0.0, 4.0, 4.0, 255.0, 255.0]);
    assert!(matches!(
        g.draw[0],
        DrawCmd::Triangle { outline: false, .. }
    ));
    assert!(matches!(g.draw[1], DrawCmd::Line { colour: 255, .. }));
}

#[test]
fn action_move_reads_its_arrows_and_move_snap_rounds() {
    let mut g = game();
    g.start();
    let id = g.instances[0].id;
    let ctx = pocketale_vm::Ctx {
        self_id: id,
        other_id: id,
    };
    // Only the arrow "up" (the eighth) is marked.
    crate::builtins::call(
        &mut g,
        ctx,
        "action_move",
        &[Value::str("000000010"), Value::Real(3.0)],
    )
    .unwrap()
    .unwrap();
    let i = g.inst(id).unwrap();
    assert!((i.vspeed + 3.0).abs() < 1e-9 && i.hspeed.abs() < 1e-9);
    g.inst_mut(id).unwrap().x = 27.0;
    crate::builtins::call(
        &mut g,
        ctx,
        "move_snap",
        &[Value::Real(20.0), Value::Real(0.0)],
    )
    .unwrap()
    .unwrap();
    assert_eq!(g.inst(id).unwrap().x, 20.0);
}

#[test]
fn background_sizes_come_from_the_loader_and_the_mouse_stays_at_zero() {
    let mut g = game();
    g.data.background_size = vec![[64.0, 32.0]];
    g.start();
    g.state.room.backgrounds[3].index = 0;
    let glob = pocketale_vm::interp::GLOBAL;
    let get = |g: &mut Game, n: &str, i| crate::vars::get(g, glob, n, i).unwrap();
    assert_eq!(get(&mut g, "background_height", Some(3)), Value::Real(32.0));
    assert_eq!(get(&mut g, "background_width", Some(2)), Value::Real(0.0));
    assert_eq!(get(&mut g, "mouse_x", None), Value::Real(0.0));
}

#[test]
fn tile_layers_hide_show_and_shift_the_tiles_of_one_depth() {
    let mut g = game();
    g.data.rooms[0].tiles = vec![pocketale_gmdata::world::Tile {
        x: 5,
        y: 6,
        background: 0,
        src: [0, 0],
        size: [4, 4],
        depth: 100,
        id: 1,
        scale: [1.0, 1.0],
        color: 0xFFFF_FFFF,
    }];
    g.start();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let tile_x = |g: &Game| {
        g.draw.iter().find_map(|c| match c {
            DrawCmd::BackgroundPart { x, .. } => Some(*x),
            _ => None,
        })
    };
    g.step();
    assert_eq!(tile_x(&g), Some(5.0));
    let r = |v: f64| Value::Real(v);
    crate::builtins::call(
        &mut g,
        ctx,
        "tile_layer_shift",
        &[r(100.0), r(10.0), r(0.0)],
    )
    .unwrap()
    .unwrap();
    g.step();
    assert_eq!(tile_x(&g), Some(15.0));
    crate::builtins::call(&mut g, ctx, "tile_layer_hide", &[r(100.0)])
        .unwrap()
        .unwrap();
    g.step();
    assert_eq!(tile_x(&g), None);
}

#[test]
fn game_restart_starts_again_and_keeps_the_files() {
    let mut g = game();
    g.start();
    g.pending_room = Some(1);
    g.step();
    assert_eq!(g.room, 1);
    g.state.files.insert("file0".into(), "saved".into());
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    crate::builtins::call(&mut g, ctx, "game_restart", &[])
        .unwrap()
        .unwrap();
    g.step();
    assert_eq!(g.room, 0);
    assert!(!g.restart);
    assert_eq!(
        g.state.files.get("file0").map(String::as_str),
        Some("saved")
    );
}

#[test]
fn an_instance_follows_a_relative_path_and_stops_at_its_end() {
    let mut g = game();
    g.data.paths = vec![crate::paths::Shape::of(&pocketale_gmdata::path::Path {
        name: "p".into(),
        smooth: false,
        closed: false,
        precision: 4,
        points: vec![
            pocketale_gmdata::path::PathPoint {
                x: 0.0,
                y: 0.0,
                speed: 100.0,
            },
            pocketale_gmdata::path::PathPoint {
                x: 10.0,
                y: 0.0,
                speed: 100.0,
            },
        ],
    })];
    g.start();
    let id = g.instances[0].id;
    {
        let i = g.inst_mut(id).unwrap();
        (i.x, i.y) = (50.0, 50.0);
    }
    let ctx = pocketale_vm::Ctx {
        self_id: id,
        other_id: id,
    };
    let r = |v: f64| Value::Real(v);
    crate::builtins::call(&mut g, ctx, "path_start", &[r(0.0), r(2.0), r(0.0), r(0.0)])
        .unwrap()
        .unwrap();
    g.step();
    // The path sets the place, whatever the step event did to x.
    assert_eq!(g.inst(id).unwrap().x, 52.0);
    // At frame 6 the position passes the end: the instance stops there.
    for _ in 0..5 {
        g.step();
    }
    let i = g.inst(id).unwrap();
    assert_eq!((i.x, i.path_index), (60.0, -1.0));
}

#[test]
fn written_and_deleted_files_are_marked_as_changed() {
    let mut g = game();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let call = |g: &mut Game, name: &str, args: &[Value]| {
        crate::builtins::call(g, ctx, name, args).unwrap().unwrap();
    };
    call(&mut g, "ini_open", &[Value::str("config.ini")]);
    call(
        &mut g,
        "ini_write_real",
        &[
            Value::str("General"),
            Value::str("Volume"),
            Value::Real(1.0),
        ],
    );
    call(&mut g, "ini_close", &[]);
    assert!(g.state.files.contains_key("config.ini"));
    assert!(g.state.files_changed.contains("config.ini"));
    g.state.files_changed.clear();
    call(&mut g, "file_delete", &[Value::str("config.ini")]);
    assert!(!g.state.files.contains_key("config.ini"));
    assert!(g.state.files_changed.contains("config.ini"));
}

#[test]
fn background_parts_and_stretched_backgrounds_make_draw_commands() {
    let mut g = game();
    g.data.background_size = vec![[10.0, 20.0]];
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let r = |v: f64| Value::Real(v);
    let part = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 2.0, 2.0, 255.0, 0.5].map(r);
    crate::builtins::call(&mut g, ctx, "draw_background_part_ext", &part)
        .unwrap()
        .unwrap();
    let stretch = [0.0, 1.0, 1.0, 30.0, 10.0].map(r);
    crate::builtins::call(&mut g, ctx, "draw_background_stretched", &stretch)
        .unwrap()
        .unwrap();
    assert!(matches!(
        g.draw[0],
        DrawCmd::BackgroundPart {
            part: [1.0, 2.0, 3.0, 4.0],
            colour: 255,
            ..
        }
    ));
    assert!(matches!(
        g.draw[1],
        DrawCmd::Background {
            xscale: 3.0,
            yscale: 0.5,
            ..
        }
    ));
}

#[test]
fn the_last_built_ins_press_keys_change_rooms_and_report_no_steam_files() {
    let mut g = game();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let r = |v: f64| Value::Real(v);
    let call = |g: &mut Game, name: &str, args: &[Value]| {
        crate::builtins::call(g, ctx, name, args).unwrap().unwrap()
    };
    call(&mut g, "keyboard_key_press", &[r(90.0)]);
    assert!(g.keys.down.contains(&90) && g.keys.pressed.contains(&90));
    call(&mut g, "keyboard_key_release", &[r(90.0)]);
    assert!(!g.keys.down.contains(&90) && g.keys.released.contains(&90));
    call(&mut g, "room_set_persistent", &[r(1.0), r(1.0)]);
    assert!(g.data.rooms[1].persistent);
    assert_eq!(
        call(&mut g, "steam_file_exists", &[Value::str("file0")]),
        r(0.0)
    );
    // A date after the year 2020: more than 43,831 days.
    let Value::Real(d) = call(&mut g, "date_current_datetime", &[]) else {
        panic!("a number was expected");
    };
    assert!(d > 43_831.0);
    call(
        &mut g,
        "draw_ellipse_color",
        &[0.0, 0.0, 4.0, 2.0, 255.0, 0.0, 0.0].map(r),
    );
    assert!(matches!(g.draw[0], DrawCmd::Ellipse { colour: 255, .. }));
}

#[test]
fn outside_room_runs_one_time_when_the_instance_leaves() {
    let mut g = game();
    // obj_a gets an Outside Room event that adds 1 to hits.
    g.data.objects[0].events[ev::OTHER] = vec![Event {
        subtype: 0,
        codes: vec![1],
    }];
    g.start();
    let id = g.instances[0].id;
    g.inst_mut(id).unwrap().x = -50.0;
    g.step();
    g.step();
    // The alarm also adds 1 at the second frame.
    assert_eq!(hits(&g, id), Some(Value::Real(2.0)));
    g.step();
    assert_eq!(hits(&g, id), Some(Value::Real(2.0)), "only when it leaves");
}

#[test]
fn room_persistent_keeps_the_instances_of_the_room() {
    let mut g = game();
    g.start();
    let id = g.instances[0].id;
    g.inst_mut(id).unwrap().x = 77.0;
    crate::vars::set(
        &mut g,
        pocketale_vm::interp::GLOBAL,
        "room_persistent",
        None,
        Value::Real(1.0),
    )
    .unwrap();
    g.pending_room = Some(1);
    g.step();
    assert_eq!(g.room, 1);
    g.pending_room = Some(0);
    g.step();
    assert_eq!(g.room, 0);
    // The instance comes back with its place after its one step in room 0.
    // It does not step while the room is not the current room.
    assert_eq!(g.inst(id).unwrap().x, 78.0);
    // The views of the room come back as the game left them.
    g.state.room.views[0].view[1] = 55.0;
    g.pending_room = Some(1);
    g.step();
    g.pending_room = Some(0);
    g.step();
    assert_eq!(g.state.room.views[0].view[1], 55.0);
}

#[test]
fn draw_getpixel_asks_the_screen_of_the_host_and_sees_the_frame_before() {
    let mut g = game();
    g.start();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let r = |v: f64| Value::Real(v);
    // With no screen, every pixel is black.
    let c = crate::builtins::call(&mut g, ctx, "draw_getpixel", &[r(1.0), r(2.0)])
        .unwrap()
        .unwrap();
    assert_eq!(c, r(0.0));
    g.screen = Some(Box::new(|g: &Game, x, y| {
        (x + 10 * y) as u32 + g.last_draw.len() as u32 * 1000
    }));
    g.draw.push(DrawCmd::Clear {
        colour: 0,
        alpha: 1.0,
    });
    g.step();
    let c = crate::builtins::call(&mut g, ctx, "draw_getpixel", &[r(1.0), r(2.0)])
        .unwrap()
        .unwrap();
    // The frame before had one command, and the pixel is 21.
    assert_eq!(c, r(1021.0));
    assert!(g.screen.is_some(), "the screen goes back after the call");
}

#[test]
fn surfaces_do_not_exist_in_this_build() {
    let mut g = game();
    let ctx = pocketale_vm::Ctx {
        self_id: -4,
        other_id: -4,
    };
    let r = |v: f64| Value::Real(v);
    let mut call = |name: &str, args: &[Value]| {
        crate::builtins::call(&mut g, ctx, name, args)
            .unwrap()
            .unwrap()
    };
    assert_eq!(call("surface_create", &[r(64.0), r(64.0)]), r(-1.0));
    assert_eq!(call("surface_exists", &[r(-1.0)]), r(0.0));
    assert_eq!(call("surface_set_target", &[r(-1.0)]), r(0.0));
    assert_eq!(call("draw_surface", &[r(-1.0), r(0.0), r(0.0)]), r(0.0));
}
