<div align="center">

![pocketale](assets/banner.svg)

### A big game in a small pocket

_Shrink your own copy of a game to a build that is smaller than 10 MiB, for Windows, macOS, and Linux._

![Rust](https://img.shields.io/badge/rust-2dd4bf?style=for-the-badge&logo=rust&logoColor=151821)
![Windows](https://img.shields.io/badge/windows-6bdc9e?style=for-the-badge&logo=windows&logoColor=151821)
![macOS](https://img.shields.io/badge/macos-d4d65a?style=for-the-badge&logo=apple&logoColor=151821)
![Linux](https://img.shields.io/badge/linux-fbbf24?style=for-the-badge&logo=linux&logoColor=151821)
![Under 10 MiB](https://img.shields.io/badge/under_10_mib-a78bfa?style=for-the-badge&logoColor=151821)
[![CI](https://img.shields.io/github/actions/workflow/status/ThePaperTrailTeam/pocketale/ci.yml?branch=main&style=for-the-badge&label=ci&labelColor=ccfbf1&color=ccfbf1)](https://github.com/ThePaperTrailTeam/pocketale/actions/workflows/ci.yml)

</div>

---

## Overview

**pocketale** makes a small build of Undertale from the files of a copy
that you own. The Windows Steam build is about 155 MiB. The goal is a build
that is smaller than 10,485,760 bytes, plays from start to end, and looks
the same as the original, pixel for pixel.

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
| 2 | Shrinker | Graphics, text, code, rooms and objects are in `game.utp`. Sound effects and music are not. |
| 3 | Engine | The VM decodes all 892,575 instructions of a real copy. The window draws and plays the opening rooms. Most of the game is not checked yet. |
| 4 | Verification | Not started. |

Size now, with no audio:

| File | Bytes |
|------|-------|
| `game.utp` | 7,941,236 |
| `pocketale-engine` (macOS, release) | 688,912 |
| **Total** | **8,630,148** of 10,485,760 |

The graphics (5,756,204 bytes) are over their budget of 3,145,728 bytes.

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
pocketale-engine out/game.utp
```

The folder must hold `data.win`, `game.ios` or `game.unx`. The tool reads
each `.ogg` file in the same folder as music.

`pocketale run <folder> --headless --frames N` runs the game with no window
and lists the built-in functions that the runtime does not have yet.

## How it works

The [design document](docs/superpowers/specs/2026-12-12-pocketale-design.md)
gives the full plan. In short:

- **Game logic.** The shrinker converts the GameMaker bytecode in your
  `data.win` to a compact bytecode. A small VM in the engine runs it. The
  engine holds our own copy of the GameMaker built-in functions. No game
  logic goes into this repository.
- **Graphics.** Lossless atlases with a palette for each atlas.
- **Sound.** Opus, mono. Each music track is stored one time, with its loop
  points. `budget.toml` sets the bytes for music, and the shrinker selects
  the highest bitrate that fits, with a lower limit of 12 kbps.
- **Window and input.** miniquad, which is pure Rust and small.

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
| `crates/engine` | The window: draws the frames and reads the keys. |
| `crates/cli` | The `pocketale` command. |
| `budget.toml` | The size budget of a build, in bytes. |
| `scripts` | The script that draws the logo and the banner. |
| `assets` | The logo, the banner, and the favicon. `scripts/make-banner.py` writes them. |
| `docs/data-win.md` | The layouts of the `data.win` chunks that the reader uses. |
| `docs/superpowers` | The design document and the plans. |

## License

pocketale is free software under the
[GNU General Public License, version 3 or later](LICENSE).

Undertale belongs to its creator. pocketale is not made by or approved by
the creator of the game. You need your own copy of the game to use it.
