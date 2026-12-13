<div align="center">

![pocketale](assets/banner.svg)

### A big game in a small pocket

_A tool that shrinks your own copy of Undertale to a playable build that is smaller than 10 MiB, for Windows, macOS, and Linux._

![Rust](https://img.shields.io/badge/rust-2dd4bf?style=for-the-badge&logo=rust&logoColor=151821)
![Windows](https://img.shields.io/badge/windows-6bdc9e?style=for-the-badge&logo=windows&logoColor=151821)
![macOS](https://img.shields.io/badge/macos-d4d65a?style=for-the-badge&logo=apple&logoColor=151821)
![Linux](https://img.shields.io/badge/linux-fbbf24?style=for-the-badge&logo=linux&logoColor=151821)
![Under 10 MiB](https://img.shields.io/badge/under_10_mib-a78bfa?style=for-the-badge&logoColor=151821)
[![CI](https://img.shields.io/github/actions/workflow/status/ThePaperTrailTeam/pocketale/ci.yml?branch=main&style=for-the-badge&label=ci&labelColor=ccfbf1&color=ccfbf1)](https://github.com/ThePaperTrailTeam/pocketale/actions/workflows/ci.yml)

</div>

---

## Overview

**pocketale** is a tool for Undertale. It makes a small build of the game
from the files of a copy that you own. The Windows Steam build is about 155 MiB. The goal is a build
that is smaller than 10,485,760 bytes and plays from start to end. The
graphics, the text and the game logic are the same as the original. The
sound effects are Opus. The music is the notes of each track, played by one
simple synth, so it sounds retro.

pocketale is a tool, not a copy of the game. You run it on your own
`data.win` and music files. This repository holds only our code. It never
holds an image, a sound, a string, a script, or a piece of music from the
game.

## Status

pocketale is not finished. The numbers below come from a GOG macOS copy
(`game.ios`, bytecode 16).

| Phase | Part | State |
|-------|------|-------|
| 1 | Analyzer | Built. Reads every chunk of a real copy with no error. |
| 2 | Shrinker | Built. Graphics, text, code, rooms, objects, sound effects and music notes are in `game.utp`. |
| 3 | Engine | Plays the opening, the first battle and the first Ruins rooms with no error. Each of the 336 rooms starts and runs with no missing built-in function. Most of the game is not played through yet. |
| 4 | Verification | `pocketale verify` checks the size limit, the sections, the music and a short run. A pre-push hook runs it. |

Size of one build (macOS, release):

| File | Bytes |
|------|-------|
| `game.utp` | 8,677,819 |
| `pocketale-engine` | 922,016 |
| **Total** | **9,599,835** of 10,485,760 |

Known gaps:

- Surfaces are not drawn. One effect (a fake crash) uses them.
- Online and console functions (Steam files, async text input) do
  nothing. The desktop build does not use them.
- The engine binary for Windows and Linux is not measured yet.

## What it does

`pocketale analyze` reads a game folder and prints:

- the size of each category: textures, sound effects, music, code, rooms,
  text, fonts, objects, sprite data, and other;
- the 30 largest assets;
- assets with the same content;
- assets that no other entry refers to (a hint only, because the game code
  can find an asset by an index that it computes);
- the total length of the music, and the Opus bitrate at which all the
  music fits the music budget.

The sum of the categories is always equal to the size of the input.

## Use

```sh
pocketale analyze "path/to/Undertale"
pocketale shrink "path/to/Undertale" out
pocketale verify out
pocketale-engine out/game.utp
```

The folder must hold `data.win`, `game.ios` or `game.unx`. The tool reads
each `.ogg` file in the same folder as music. The shrinker knows the
SHA-256 hash of each tested version of the data file. It refuses a version
that it does not know. Add `--force` to continue at your own risk.

The engine keeps the save files of the game in the data folder of the user:
`~/Library/Application Support/pocketale` on macOS, `%APPDATA%\pocketale`
on Windows, and `~/.local/share/pocketale` on Linux. `--saves DIR` selects
another folder.

Other commands:

- `pocketale play out/game.utp --frames N --keys SCRIPT --shots DIR` plays
  with no window, presses keys from a script, and writes frames as PNG
  files.
- `pocketale run <folder> --headless --frames N` runs the game from the
  data file with no window, and lists the built-in functions that the
  runtime does not have.

To run `pocketale verify` before each push, turn on the hook one time:

```sh
git config core.hooksPath scripts/hooks
```

## How it works

The [design document](docs/superpowers/specs/2026-12-12-pocketale-design.md)
gives the full plan. In short:

- **Game logic.** The shrinker converts the GameMaker bytecode in your
  `data.win` to a compact bytecode. A small VM in the engine runs it. The
  engine holds our own copy of the GameMaker built-in functions. No game
  logic goes into this repository.
- **Graphics.** Lossless atlases with a palette for each atlas.
- **Sound effects.** Opus, mono, 24 kbps, encoded in pure Rust.
- **Music.** The shrinker finds the notes of each track with the
  basic-pitch model (Apache License 2.0, by Spotify), which runs in pure
  Rust. `game.utp` holds only the notes. The engine plays them with one
  simple synth when the game starts a track.
- **Window, input and audio.** miniquad and tinyaudio, which are small.

The size limit counts the engine binary for one OS plus `game.utp`.

## Build from source

You need Rust 1.100.0. `rust-toolchain.toml` selects it.

```sh
cargo build --release
cargo test --workspace
```

The tests build their own synthetic game files. No test needs the game.

## Project layout

| Path | What it holds |
|------|---------------|
| `crates/gmdata` | The reader of `data.win` and of Ogg Vorbis lengths. |
| `crates/analyze` | The size report, the duplicates, and the assets with no reference. |
| `crates/pack` | The `game.utp` format, with a reader in pure Rust. |
| `crates/shrink` | Builds `game.utp`. |
| `crates/vm` | Decodes and runs the GameMaker bytecode. |
| `crates/runtime` | Instances, events, rooms and the built-in functions. |
| `crates/engine` | The window, the audio, the synth and the save folder. |
| `crates/cli` | The `pocketale` command. |
| `budget.toml` | The size budget of a build, in bytes. |
| `scripts` | The script that draws the logo and the banner, and the pre-push hook. |
| `crates/shrink/models` | The basic-pitch model and its license. |
| `assets` | The logo, the banner, and the favicon. `scripts/make-banner.py` writes them. |
| `docs/data-win.md` | The layouts of the `data.win` chunks that the reader uses. |
| `docs/superpowers` | The design document and the plans. |

## License

pocketale is free software under the
[GNU General Public License, version 3 or later](LICENSE).

The basic-pitch model in `crates/shrink/models/basic-pitch` is under the
Apache License 2.0, copyright 2022 Spotify AB.

Undertale belongs to its creator. pocketale is not made by or approved by
the creator of the game. You need your own copy of the game to use it.
