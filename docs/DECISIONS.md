# Decisions

Each entry gives the date, the decision, and the reason. The newest entry
is first.

## 2026-12-13: The CPU draws a frame for draw_getpixel

**Decision.** The engine gives the runtime a screen: it draws the commands
of the frame before on the CPU, one time for each frame that asks, and
reads the pixel. The play command and the tests use the same renderer.

**Reason.** The game reads screen pixels to make the dust of a monster.
The GPU frame is not readable in a simple way on all three systems. The
CPU renderer already exists for the play command, and it draws the same
triangles as the window.

## 2026-12-13: The shrinker knows the input by its hash

**Decision.** The shrinker holds a list of the SHA-256 hashes of the tested
versions of the data file. It refuses another file, unless the user adds
`--force`. The list has one entry now: the GOG macOS `game.ios`.

**Reason.** The design asks for it. Another version can have other chunk
layouts, and a build from it can fail in ways that are hard to see. A hash
is not content of the game.

## 2026-12-13: Notes come from basic-pitch, run in pure Rust

**Decision.** The shrinker runs the ICASSP 2022 model of basic-pitch 0.4.0
with tract, a runtime for ONNX in pure Rust. The model file (230,444 bytes,
Apache License 2.0) is in the repository. The note step is our own Rust
version of the basic-pitch steps, with no pitch bends.

**Reason.** The human heard and accepted notes from this model. tract gives
the same activations as onnxruntime on a test window, with no native
library to install. On one 91 s track the Rust step gives 694 notes, and
the Python package gives 698. The small difference comes from the
resampler.

## 2026-12-13: Sound effects are Opus at 24 kbps, encoded in pure Rust

**Decision.** The shrinker decodes each AUDO entry (WAV or Ogg Vorbis),
mixes it to mono, resamples it to 24 kHz, and encodes it with opus-pure at
24 kbps. The engine decodes with the same crate and plays the mix with
tinyaudio.

**Reason.** The sound effects are only 210 s long. At 24 kbps they take
559,990 bytes, well inside their budget. opus-pure needs no C library, so
the build is the same on the three systems.

## 2026-12-13: One simple synth for all music

**Decision.** The engine plays all note data with one simple synth: a few
harmonics and an envelope. This replaces the decision of fitted
instruments below.

**Reason.** A test fitted 4 instruments to one track from its own sound.
The human heard no difference from the simple synth. Fitted instruments
add work and bytes for no gain that a person can hear.

## 2026-12-13: The instruments are fitted to each track

**Decision.** The shrinker builds the instruments of each track from the
sound of that track, on the user's computer. It does not use one synth for
all tracks.

**Reason.** One synth makes every track sound the same. Fitted instruments
cost more bytes, but they stay inside the music budget of 1.5 MiB and sound
closer to each track.

## 2026-12-13: The music is note data, played by a small synth

**Decision.** The shrinker converts each music track to notes on the
user's computer, with a transcription model. The engine plays the notes
with small instruments. A track that is not music with notes uses Opus.

**Reason.** The music to keep is 7,753 s. In the bytes that are left for
music, Opus gives about 4 kbps. The human listened to Opus at 12 kbps and
6 kbps and judged both too poor. A test on one full track gave 695 notes in
3,248 bytes for 91 s. The human listened and accepted the retro sound.

**What it costs.** The music is not the same as the original recording.
The rest of the game stays faithful.

**What stays the same.** No notes of a track go into the repository. The
transcription runs only on the user's computer.

## 2026-12-12: The game data file can be game.ios or game.unx

**Decision.** `pocketale analyze` looks for `data.win`, `game.ios`, then
`game.unx`.

**Reason.** The copy of the human is the GOG macOS build. It keeps its data
in `game.ios`, in the same FORM format.

## 2026-12-12: miniquad for the window, input, and sound output

**Decision.** The engine uses miniquad.

**Reason.** It is pure Rust and small. SDL2 adds about 1.5 to 2 MB to each
binary, and winit with wgpu adds about 3 to 6 MB.

## 2026-12-12: The game logic runs in our own VM

**Decision.** The shrinker converts the GameMaker bytecode of the user's
copy to a compact bytecode. A VM in the engine runs it.

**Reason.** A port of the game logic by hand puts game code in the
repository. Compilation to Rust needs a Rust toolchain on each computer.
