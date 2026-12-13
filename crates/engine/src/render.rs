//! The window: textures from the atlases, a fixed frame loop, keys, and
//! drawing.

use miniquad::{
    Backend, Bindings, BlendFactor, BlendState, BlendValue, BufferLayout, BufferSource, BufferType,
    BufferUsage, Equation, EventHandler, FilterMode, KeyCode, KeyMods, MipmapFilterMode,
    PassAction, Pipeline, PipelineParams, RenderingBackend, ShaderMeta, ShaderSource, TextureId,
    UniformBlockLayout, VertexAttribute, VertexFormat, window,
};
use pocketale_runtime::{Game, audio::AudioCmd};

use crate::{
    input::gm_key,
    load::Loaded,
    output::Output,
    quad::{Assets, Builder, HEIGHT, ViewMap, WIDTH},
};

/// GameMaker 1.4 games in this build run at 30 frames each second.
const STEP: f64 = 1.0 / 30.0;
/// The most game frames the loop runs between two drawn frames, so a slow
/// draw does not make the game run ahead.
const MAX_STEPS: u32 = 4;
/// Vertices in one draw call. Each batch goes in parts of this size.
const MAX_VERTICES: usize = 60_000;

const VERTEX: &str = r#"#version 100
attribute vec2 in_pos;
attribute vec2 in_uv;
attribute vec4 in_colour;
varying lowp vec2 uv;
varying lowp vec4 colour;
void main() {
    gl_Position = vec4(in_pos, 0.0, 1.0);
    uv = in_uv;
    colour = in_colour;
}
"#;

const FRAGMENT: &str = r#"#version 100
varying lowp vec2 uv;
varying lowp vec4 colour;
uniform sampler2D tex;
void main() {
    gl_FragColor = texture2D(tex, uv) * colour;
}
"#;

/// What the window reports when it closes after `--frames`.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub frames: u64,
    pub draw_commands: usize,
    pub batches: usize,
    pub skipped: usize,
    /// Sounds that the game started.
    pub sounds: u64,
    pub audio_device: bool,
}

pub struct Stage {
    ctx: Box<dyn RenderingBackend>,
    game: Game,
    loaded: Loaded,
    textures: Vec<TextureId>,
    white: TextureId,
    pipeline: Pipeline,
    bindings: Bindings,
    last: f64,
    acc: f64,
    frames_left: Option<u64>,
    pub report: Report,
    audio: Output,
    saves: Option<std::path::PathBuf>,
}

/// Expands an atlas to RGBA bytes.
fn rgba_bytes(a: &pocketale_pack::graphics::Atlas) -> Vec<u8> {
    let mut out = Vec::with_capacity(a.width as usize * a.height as usize * 4);
    for y in 0..a.height as usize {
        for x in 0..a.width as usize {
            out.extend_from_slice(&a.pixel(x, y));
        }
    }
    out
}

impl Stage {
    pub fn new(
        mut loaded: Loaded,
        frames: Option<u64>,
        saves: Option<std::path::PathBuf>,
    ) -> Result<Stage, String> {
        let mut ctx = window::new_rendering_backend();
        if ctx.info().backend != Backend::OpenGl {
            return Err("the engine needs the OpenGL backend".into());
        }
        let shader = ctx
            .new_shader(
                ShaderSource::Glsl {
                    vertex: VERTEX,
                    fragment: FRAGMENT,
                },
                ShaderMeta {
                    images: vec!["tex".into()],
                    uniforms: UniformBlockLayout {
                        uniforms: Vec::new(),
                    },
                },
            )
            .map_err(|e| format!("{e:?}"))?;
        let pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("in_pos", VertexFormat::Float2),
                VertexAttribute::new("in_uv", VertexFormat::Float2),
                VertexAttribute::new("in_colour", VertexFormat::Float4),
            ],
            shader,
            PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
        );
        let mut textures = Vec::with_capacity(loaded.graphics.atlases.len());
        for a in &loaded.graphics.atlases {
            let t = ctx.new_texture_from_rgba8(a.width.max(1), a.height.max(1), &rgba_bytes(a));
            ctx.texture_set_filter(t, FilterMode::Nearest, MipmapFilterMode::None);
            textures.push(t);
        }
        let white = ctx.new_texture_from_rgba8(1, 1, &[255, 255, 255, 255]);
        let vertex_buffer = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Stream,
            BufferSource::empty::<[f32; 8]>(MAX_VERTICES),
        );
        let indices: Vec<u32> = (0..MAX_VERTICES as u32).collect();
        let index_buffer = ctx.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&indices),
        );
        let bindings = Bindings {
            vertex_buffers: vec![vertex_buffer],
            index_buffer,
            images: vec![white],
        };
        let mut game = Game::new(loaded.data.clone());
        game.screen = Some(crate::soft::screen(loaded.graphics.clone(), &loaded.data));
        if let Some(dir) = &saves {
            game.state.files = crate::saves::load(dir);
        }
        game.start();
        let audio = Output::open();
        audio.apply(&game.state.audio.cmds, &mut loaded.sounds);
        let report = Report {
            audio_device: audio.open,
            sounds: count_plays(&game.state.audio.cmds),
            ..Default::default()
        };
        Ok(Stage {
            ctx,
            game,
            loaded,
            textures,
            white,
            pipeline,
            bindings,
            last: miniquad::date::now(),
            acc: 0.0,
            frames_left: frames,
            report,
            audio,
            saves,
        })
    }

    /// How many times the synth played a music track.
    pub fn music_renders(&self) -> u64 {
        self.loaded.sounds.renders
    }

    fn view(&self) -> ViewMap {
        ViewMap::of_room(&self.game.state.room)
    }
}

impl EventHandler for Stage {
    fn update(&mut self) {
        let now = miniquad::date::now();
        self.acc += now - self.last;
        self.last = now;
        let mut steps = 0;
        while self.acc >= STEP && steps < MAX_STEPS {
            self.game.step();
            let cmds = &self.game.state.audio.cmds;
            self.audio.apply(cmds, &mut self.loaded.sounds);
            self.report.sounds += count_plays(cmds);
            if let Some(dir) = &self.saves
                && let Err(e) = crate::saves::store(dir, &mut self.game.state)
            {
                eprintln!("cannot save in {}: {e}", dir.display());
                self.saves = None;
            }
            self.acc -= STEP;
            steps += 1;
            self.report.frames += 1;
            if let Some(n) = self.frames_left.as_mut() {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    window::request_quit();
                }
            }
        }
        if self.acc > STEP * MAX_STEPS as f64 {
            self.acc = 0.0;
        }
        if self.game.ended {
            window::request_quit();
        }
    }

    fn draw(&mut self) {
        let data = &self.loaded.data;
        let assets = Assets::new(
            &self.loaded.graphics,
            &data.sprites,
            &data.backgrounds,
            &data.fonts,
        );
        let view = self.view();
        let mut b = Builder::default();
        for cmd in &self.game.draw {
            b.add(&assets, &view, cmd);
        }
        self.report.draw_commands = self.game.draw.len();
        self.report.batches = b.batches.len();
        self.report.skipped = b.skipped;

        self.ctx
            .begin_default_pass(PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
        self.ctx.apply_pipeline(&self.pipeline);
        for batch in &b.batches {
            let texture = batch
                .texture
                .and_then(|t| self.textures.get(t as usize).copied())
                .unwrap_or(self.white);
            for part in batch.vertices.chunks(MAX_VERTICES) {
                // Window pixels to clip space: x from -1 to 1, y up.
                let data: Vec<[f32; 8]> = part
                    .iter()
                    .map(|v| {
                        let x = v.pos[0] / (WIDTH / 2.0) - 1.0;
                        let y = 1.0 - v.pos[1] / (HEIGHT / 2.0);
                        [
                            x,
                            y,
                            v.uv[0],
                            v.uv[1],
                            v.colour[0],
                            v.colour[1],
                            v.colour[2],
                            v.colour[3],
                        ]
                    })
                    .collect();
                self.ctx
                    .buffer_update(self.bindings.vertex_buffers[0], BufferSource::slice(&data));
                self.bindings.images = vec![texture];
                self.ctx.apply_bindings(&self.bindings);
                self.ctx.draw(0, data.len() as i32, 1);
            }
        }
        self.ctx.end_render_pass();
        self.ctx.commit_frame();
    }

    fn key_down_event(&mut self, key: KeyCode, _mods: KeyMods, repeat: bool) {
        if let Some(k) = gm_key(key)
            && !repeat
        {
            self.game.keys.down.insert(k);
            self.game.keys.pressed.insert(k);
        }
    }

    fn key_up_event(&mut self, key: KeyCode, _mods: KeyMods) {
        if let Some(k) = gm_key(key) {
            self.game.keys.down.remove(&k);
            self.game.keys.released.insert(k);
        }
    }
}

fn count_plays(cmds: &[AudioCmd]) -> u64 {
    cmds.iter()
        .filter(|c| matches!(c, AudioCmd::Play { .. }))
        .count() as u64
}
