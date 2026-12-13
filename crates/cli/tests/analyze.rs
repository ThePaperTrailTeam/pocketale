//! Runs the binary. Each test makes its own folder.

// The helpers in this file run only in tests. A failed unwrap is a failed test.
#![allow(clippy::unwrap_used)]

use std::{fs, path::PathBuf, process::Command};

fn temp_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pocketale-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pocketale"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn missing_data_win_names_path() {
    let dir = temp_folder("missing");
    let (ok, _, err) = run(&["analyze", dir.to_str().unwrap()]);
    assert!(!ok);
    assert!(err.contains("data.win"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn analyzes_a_minimal_file() {
    let dir = temp_folder("minimal");
    // A FORM with one empty chunk.
    let mut data = b"FORM".to_vec();
    data.extend_from_slice(&8u32.to_le_bytes());
    data.extend_from_slice(b"ZZZZ");
    data.extend_from_slice(&0u32.to_le_bytes());
    fs::write(dir.join("data.win"), &data).unwrap();
    fs::write(dir.join("not_music.txt"), b"x").unwrap();
    let (ok, out, err) = run(&["analyze", dir.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert!(out.contains("input: 16 B (16 bytes)"), "{out}");
    assert!(out.contains("Ogg Vorbis tracks: 0"), "{out}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn damaged_file_gives_an_error() {
    let dir = temp_folder("damaged");
    fs::write(dir.join("data.win"), b"NOTAFORM").unwrap();
    let (ok, _, err) = run(&["analyze", dir.to_str().unwrap()]);
    assert!(!ok);
    assert!(err.contains("FORM"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reads_game_ios_of_the_macos_build() {
    let dir = temp_folder("ios");
    let mut data = b"FORM".to_vec();
    data.extend_from_slice(&0u32.to_le_bytes());
    fs::write(dir.join("game.ios"), &data).unwrap();
    let (ok, out, err) = run(&["analyze", dir.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert!(out.contains("input: 8 B (8 bytes)"), "{out}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shrink_writes_game_utp_and_reports_its_size() {
    let dir = temp_folder("shrink");
    let mut data = b"FORM".to_vec();
    data.extend_from_slice(&12u32.to_le_bytes());
    data.extend_from_slice(b"OPTN");
    data.extend_from_slice(&4u32.to_le_bytes());
    data.extend_from_slice(&[1, 2, 3, 4]);
    fs::write(dir.join("data.win"), &data).unwrap();
    let out = dir.join("out");
    // The synthetic file is not a known version, so the command refuses it.
    let (ok, _, err) = run(&["shrink", dir.to_str().unwrap(), out.to_str().unwrap()]);
    assert!(!ok);
    assert!(err.contains("--force"), "{err}");
    assert!(!out.join("game.utp").exists());
    let (ok, stdout, err) = run(&[
        "shrink",
        dir.to_str().unwrap(),
        out.to_str().unwrap(),
        "--force",
    ]);
    assert!(ok, "{err}");
    let size = fs::metadata(out.join("game.utp")).unwrap().len();
    assert!(stdout.contains(&format!("({size} bytes)")), "{stdout}");
    let total = stdout
        .lines()
        .find(|l| l.trim_start().starts_with("total"))
        .unwrap();
    assert!(total.ends_with(&size.to_string()), "{total}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_run_reports_errors_of_a_game_with_no_rooms() {
    let dir = temp_folder("run");
    let mut data = b"FORM".to_vec();
    data.extend_from_slice(&0u32.to_le_bytes());
    fs::write(dir.join("data.win"), &data).unwrap();
    let (ok, out, err) = run(&["run", dir.to_str().unwrap(), "--headless", "--frames", "2"]);
    assert!(ok, "{err}");
    assert!(out.contains("missing built-in functions: 0"), "{out}");
    assert!(out.contains("room 0 does not exist"), "{out}");
    let _ = fs::remove_dir_all(&dir);
}
