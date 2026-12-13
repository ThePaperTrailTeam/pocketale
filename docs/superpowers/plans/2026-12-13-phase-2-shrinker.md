# Phase 2: the shrinker, first part. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task by task.

**Goal:** `pocketale shrink <game folder> <out folder>` writes `game.utp`
and prints the bytes of each section.

**Architecture:** `pack` defines the container and holds one reader and one
writer. The reader decodes with `ruzstd`, which is pure Rust, so the engine
can use it. The writer, behind the feature `write`, compresses with `zstd`.
`shrink` builds each section from the `gmdata` entries.

**Spec:** `docs/superpowers/specs/2026-12-12-pocketale-design.md`

## Global Constraints

- The same as Phase 1. The repository never holds content of the game.
- The engine must be able to read `game.utp` with no C code.
- Each section is lossless, except audio.

## Scope of this part

This part builds the container, the graphics section, and first versions of
the text, code, room and object sections. The first versions store the
chunk bytes, compressed. Later parts replace them:

- code: our compact bytecode, with the VM (Phase 3);
- rooms and objects: compact tables, when the engine reads them;
- sound effects: Opus;
- music: note data from the transcription model, played by the synth.

## Review Focus

- A page item outside its texture page: the shrinker reports it and stops.
- An atlas with more than 256 colours: the shrinker splits it.
- A section that is larger after compression: the writer stores it raw.
- A damaged `game.utp`: the reader returns an error, not a panic.
- The pixels of each page item come back exactly from the atlas.

---

### Task 1: The container (`crates/pack`)

**Produces:** `Kind([u8; 4])`, `PackWriter::new(input_hash: [u8; 32])`,
`PackWriter::add(kind, bytes)`, `PackWriter::finish() -> Vec<u8>`,
`Pack::parse(&[u8]) -> Result<Pack, Error>`,
`Pack::section(kind) -> Result<Option<Vec<u8>>, Error>`,
`Pack::sizes() -> Vec<(Kind, u32 packed, u32 unpacked)>`.

Tests: round trip of three sections; raw storage when zstd does not help;
damaged header, table, and section data give errors.

### Task 2: Graphics (`crates/shrink/src/graphics.rs`)

**Produces:** `build_graphics(game, data) -> Result<Graphics, Error>` and
`Graphics::encode() -> Vec<u8>`, `Graphics::decode(&[u8])` for tests.

Each unique image (by pixel hash) goes into an atlas with shelf packing.
Each atlas has its own palette and a depth of 1, 2, 4 or 8 bits. The item
table maps each page item offset to its atlas rectangle and keeps the
target and bounding values.

Tests: the pixels of each item come back exactly; two items with the same
pixels share one rectangle; a 300-colour input gives two atlases.

### Task 3: Text, code, rooms, objects (first versions)

Each is a section of the chunk bytes. Test: the section bytes equal the
chunk bytes after decode.

### Task 4: The command

`pocketale shrink <folder> <out>` writes `out/game.utp` and prints, for each
section, the packed and unpacked bytes and the total.

Test: on a synthetic game, the command writes a file that `Pack::parse`
accepts, and the report total equals the file size.
