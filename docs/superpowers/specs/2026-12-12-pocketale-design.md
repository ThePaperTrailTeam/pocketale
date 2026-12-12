# pocketale design

Date: 2026-12-12. Changed 2026-12-13: music is note data (see Music).
Status: approved.

## Intent

Undertale (the Windows Steam build) is about 155 MiB.
pocketale makes a build of the same game that is smaller than
10,485,760 bytes.
The small build stays fully playable and faithful to the original.
The music is the one exception: it plays as note data through a small
synth, so it sounds retro and not the same as the original recording.

pocketale is a tool.
The user runs it on a copy of the game that the user owns.
The tool reads `data.win` and the music `.ogg` files and writes the small
build.
The repository holds only our code.
It never holds an asset, a string, a script, or a piece of music from the
game.

## Goals

- `pocketale shrink` writes a build that runs on Windows, macOS, and Linux.
- For each OS, the engine binary plus `game.utp` is smaller than
  10,485,760 bytes.
- The game plays from the first room to each ending.
- Graphics are lossless. Each frame agrees pixel for pixel with the
  original at the checkpoints.
- Each run prints a byte report for each category.

## Non-goals

- Support for other GameMaker games. The design does not stop it, but no
  work goes into it.
- Support for other versions of Undertale in the first release.
- Mods, an editor, or new content.
- A mobile or web build.

## Anti-goals

These make the project a failure, even if the build runs.

- Game content in the repository, in a release, or in CI logs.
  This includes code that we port from the game scripts by hand, and music
  that we transcribe by hand.
- A build that drops content to get under the limit.
- A build that is under the limit on one OS only.

## Constraints

- Input: the Windows Steam `data.win` and the music folder next to it.
- The tool identifies the input by its SHA-256 hash.
  It refuses a hash that it does not know.
  `--force` lets the user continue at the user's own risk.
- The limit counts the bytes of the files that the user receives for one
  OS: the engine binary and `game.utp`. Save files are not in the count,
  because the game makes them when it runs.
- Rust, edition 2024. Each dependency version is exact.

## Approaches

### Game logic

1. **Compile the game bytecode, and run it in our VM (chosen).**
   The shrinker reads the GameMaker bytecode from the user's `data.win`.
   It converts the bytecode to our compact bytecode.
   A small VM in the engine runs it.
   The engine also holds our own copy of the GameMaker built-in functions.
   No game logic goes into the repository.
2. Compile the game bytecode to native Rust.
   Each user needs a Rust toolchain, and each script makes the binary
   larger. Not chosen.
3. Port the game logic to Rust by hand.
   This puts game code in the repository. Not chosen.

### Window, input, and sound

1. **miniquad, with a small audio output crate (chosen).**
   Pure Rust. No system library to ship. A release build is a few hundred
   KB. We write a sprite batcher and an audio mixer. Both are small.
2. SDL2, linked statically.
   Mature, but it adds about 1.5 to 2 MB to each binary. Not chosen.
3. winit and wgpu.
   The binary is about 3 to 6 MB. Not chosen.

### Music

Phase 1 measured 142.7 minutes of music. Storing each loop once leaves
7,753 s (see `docs/measurements.md`). That changed the choice.

1. **Note data, played by a small synth (chosen on 2026-12-13).**
   On the user's computer, a transcription model converts each track to
   notes. The engine plays the notes with small instruments. A test on one
   full track gave 695 notes in 3,248 bytes for 91 s. The human listened and
   accepted the retro sound.
   The transcription runs only on the user's computer. The repository holds
   the tool and the model, never notes of a track.
2. Opus, mono. At the bytes that are left for music, the bitrate is about
   4 kbps. The human judged even 12 kbps too poor. Not chosen.
3. A neural codec trained on the user's music. About 3 to 4 MB, and its
   quality is unknown. Not chosen, but it stays a possible later step.
4. Notes that we write by hand. That is a transcription of the music, and it
   cannot go into the repository. Not chosen.

A track that is not music with notes (ambience, noise, voices) uses Opus,
mono, at a low bitrate. The shrinker decides for each track and prints the
decision.

## Size budget

Provisional. Phase 1 measures the real sizes, and we change these values
then. The values are in `budget.toml`. CI and `pocketale verify` read them
from there.

| Category                 | Budget   |
|--------------------------|----------|
| Engine binary, each OS   | 1.0 MiB  |
| Graphics, fonts included | 3.0 MiB  |
| Code, rooms, text        | 1.0 MiB  |
| Sound effects            | 2.5 MiB  |
| Music, instruments included | 1.5 MiB |
| Margin                   | 1.0 MiB  |

Note data for all music is about 275 KB, from the one-track test. The music
budget also holds the instruments and the Opus tracks that are not notes.
The sound effects take 32.6 MiB now, so they receive the bytes that music
no longer needs.

## Repository

```
Cargo.toml          workspace, exact versions, workspace lints
budget.toml         the size budget
crates/
  gmdata/           read data.win
  pack/             the game.utp format: one reader, one writer
  analyze/          the size report, duplicates, assets with no reference
  shrink/           encoders: graphics, text, audio, rooms, code
  vm/               the bytecode VM and the GameMaker built-in functions
  engine/           window, input, audio, renderer, main loop, saves
  cli/              the binary: pocketale analyze | shrink | run | verify
docs/
  format.md         the game.utp format
  DECISIONS.md      each decision, with its reason
  superpowers/specs this design
.github/workflows/ci.yml
.githooks/pre-push  runs pocketale verify when the user sets the game path
```

`engine` does not depend on `shrink` or `analyze`.
`pocketale run` starts the engine in the same binary as the tools.
The release of the engine alone is a second binary, `pocketale-engine`,
built from the `engine` crate. That binary is the one the size limit counts.

## Phase 1: the analyzer

- `gmdata` reads the chunks of the FORM file: GEN8, OPTN, EXTN, SOND, AGRP,
  SPRT, BGND, PATH, SCPT, GLOB, SHDR, FONT, TMLN, OBJT, ROOM, DAFL, TPAG,
  CODE, VARI, FUNC, STRG, TXTR, AUDO. UndertaleModTool's documentation of
  the format is the reference. We read it. We do not copy its code.
- `pocketale analyze <game folder>` prints:
  - bytes for each category: textures, sound effects, code, rooms, text,
    fonts, music, other;
  - the 30 largest assets;
  - duplicates, found by a hash of the decoded pixels or samples;
  - assets with no reference from code or rooms.
- The last list is a hint only. GML can find an asset by a computed index.
  The shrinker does not remove an asset because of this list.
- Phase 1 also measures the total length of the music loops.

Tests build a small synthetic `data.win` inside each test, with a test
writer in `gmdata`. No test reads game files.

## Phase 2: the shrinker

`pocketale shrink <game folder> <out folder>` writes `game.utp` and copies
the engine binary for the current OS next to it.
`--target windows|macos|linux` copies the engine for another OS.
Each run prints the byte report.

### The game.utp format

- A header: magic `PTUP`, format version, the SHA-256 of the input.
- A table of sections: kind, offset, packed size, unpacked size.
- One section for each category. zstd compresses each section.
  The section can use a dictionary that we train on the user's data during
  the run. The file holds the dictionary.
  The engine decodes with `ruzstd`, which is pure Rust.

The sections:

- **Graphics.** The shrinker cuts each sprite frame, background, and font
  glyph out of the texture pages. It packs them into new atlases.
  Each atlas has its own palette. A pixel is an index of 1, 2, 4, or 8 bits.
  The shrinker splits an atlas that has more than 256 colours.
  The result is lossless.
- **Text.** The string table. The zstd dictionary does the shared
  compression.
- **Code.** Our bytecode (see below). One table holds all the names.
- **Rooms.** Tiles and instances, sorted, with delta-coded positions.
- **Objects.** Events, parents, sprites, masks, and flags.
- **Sound effects.** Opus, mono, about 24 kbps.
- **Music.** For each track: note events (time, pitch, length, velocity,
  instrument), delta-coded, then zstd. Each track has a loop start and a
  loop end. The section also holds the instruments: small synth settings or
  short wavetables. A track that is not notes is Opus, mono.

One Opus decoder serves the sound effects and the tracks that are not
notes. The note synth is our own code.
The first choice is libopus, built from C. Phase 1 looks for a pure Rust
decoder. `docs/DECISIONS.md` records the result.

`docs/format.md` holds the full byte layout. It changes in the same commit
as the code that writes it.

## Phase 3: the engine

### The VM

- Stack based, like the GameMaker VM, but with our own compact encoding.
- The shrinker converts each GameMaker instruction to one or more of our
  instructions. It resolves names to indexes. It removes code that nothing
  can reach.
- The VM implements the GameMaker 1.4 rules: instances and objects, event
  order, parents and inheritance, `self`, `other`, `global`, `with`,
  alarms, arrays with one and two dimensions, `ds_map`, `ds_list`,
  `script_execute`, strings, and the GML rules for real and string values.
- The built-in functions are our own code. Each function has a test.
  The VM reports each built-in function that the game calls and that we
  do not have yet. This list drives the work.

### The runtime

- A 640x480 window. The game draws at 320x240 and the engine scales it.
- Views, surfaces, sprites, backgrounds, tiles, fonts, blending, and alpha.
- Keyboard and gamepad input, mapped like the original.
- Audio: a mixer for sound effects and music, with gain, pitch, and loops.
- Files: the game writes its save files and its ini file with GML file
  functions. The engine keeps them in the save folder of the OS.
- A fixed step of 30 frames each second, like the original.
- `--record` and `--replay` write and read the input of each frame, and
  the seed of the random number generator. Verification uses them.

### Milestones

1. The VM runs the title screen and the name screen.
2. The Ruins are fully playable, with music, and the build is smaller than
   5 MiB.
3. Each area after the Ruins, one at a time.
4. Each ending.

## Phase 4: verification

- A checkpoint is a save file, plus a replay of the input from that save.
  It also holds the frame numbers to compare.
- Checkpoints are in the repository. They hold no game content: a save file
  holds the state of the player only.
  The builder confirms this for each save file before it goes in.
- The reference frames come from the original game on the user's computer.
  A capture harness plays the same input in the original (Windows, or Wine
  on macOS and Linux) and saves the frames. The frames stay on the user's
  computer. They never go into the repository.
- Undertale uses random numbers. The capture harness sets the same seed
  in the original. If the harness cannot do this, a checkpoint compares
  only frames that do not depend on a random number.
- `pocketale verify <game folder>` builds the small build, runs each
  checkpoint, and compares each frame pixel for pixel. It prints the byte
  report and fails if the build for any OS is 10,485,760 bytes or more.
- CI cannot hold the game files. On each push, CI:
  - runs `cargo fmt --check`, `cargo clippy`, and `cargo test` on Linux,
    macOS, and Windows;
  - builds `pocketale-engine` for each OS and fails if it is larger than its
    budget;
  - prints the size of each engine binary.
- The full 10 MiB check runs in `pocketale verify`, on the user's computer,
  from the pre-push hook.

## Left to the builder

- The audio output crate. Select the smallest crate that works on all
  three OSes, and record the measured size.
- The exact bytecode version of the input. Read it from GEN8 and record it.
- The macOS package: a plain binary, or an `.app` folder.
- How the capture harness controls the original game.
- The order of the built-in functions, from the list that the VM reports.

## Open questions

- The path to the user's copy of the game. Phase 1 needs it.
