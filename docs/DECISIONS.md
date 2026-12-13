# Decisions

Each entry gives the date, the decision, and the reason. The newest entry
is first.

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
