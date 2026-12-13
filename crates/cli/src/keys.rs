//! A script of key presses for a run with no window.
//!
//! The script is a list of items, with spaces or commas between them. An
//! item is `START[+HOLD][xCOUNT/EVERY]:KEY`:
//!
//! - `START`: the frame of the first press;
//! - `HOLD`: the frames the key stays down (2 if it is not given);
//! - `COUNT` and `EVERY`: press the key `COUNT` times, `EVERY` frames apart;
//! - `KEY`: z, x, c, enter, esc, shift, ctrl, space, backspace, up, down,
//!   left, right, f4, or one letter or digit.
//!
//! For example, `90x20/12:z 400+30:right` presses Z 20 times from frame 90,
//! then holds the right arrow for 30 frames from frame 400.

/// A key goes down or up at the start of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Event {
    pub frame: u64,
    /// Up comes before down at the same frame.
    pub down: bool,
    pub key: u32,
}

fn key_code(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    Some(match n.as_str() {
        "left" => 37,
        "up" => 38,
        "right" => 39,
        "down" => 40,
        "enter" => 13,
        "esc" => 27,
        "space" => 32,
        "backspace" => 8,
        "shift" => 16,
        "ctrl" => 17,
        "f4" => 115,
        _ if n.len() == 1 && n.as_bytes()[0].is_ascii_alphanumeric() => {
            n.as_bytes()[0].to_ascii_uppercase() as u32
        }
        _ => return None,
    })
}

fn number(s: &str, item: &str) -> Result<u64, String> {
    s.parse()
        .map_err(|_| format!("the key item {item:?} has a bad number {s:?}"))
}

/// Reads a script. Returns the events in time order.
pub fn parse(script: &str) -> Result<Vec<Event>, String> {
    let mut out = Vec::new();
    for item in script
        .split([' ', ',', '\n', '\t'])
        .filter(|s| !s.is_empty())
    {
        let (when, key) = item
            .split_once(':')
            .ok_or_else(|| format!("the key item {item:?} has no ':'"))?;
        let key = key_code(key).ok_or_else(|| format!("the key {key:?} is not known"))?;
        let (when, repeat) = match when.split_once('x') {
            Some((w, r)) => (w, Some(r)),
            None => (when, None),
        };
        let (start, hold) = match when.split_once('+') {
            Some((s, h)) => (number(s, item)?, number(h, item)?.max(1)),
            None => (number(when, item)?, 2),
        };
        let (count, every) = match repeat {
            Some(r) => {
                let (c, e) = r
                    .split_once('/')
                    .ok_or_else(|| format!("the key item {item:?} needs COUNT/EVERY"))?;
                (number(c, item)?, number(e, item)?.max(1))
            }
            None => (1, 1),
        };
        for i in 0..count {
            let frame = start + i * every;
            out.push(Event {
                frame,
                down: true,
                key,
            });
            out.push(Event {
                frame: frame + hold,
                down: false,
                key,
            });
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_press_holds_for_two_frames() {
        assert_eq!(
            parse("10:z").unwrap(),
            [
                Event {
                    frame: 10,
                    down: true,
                    key: 90
                },
                Event {
                    frame: 12,
                    down: false,
                    key: 90
                }
            ]
        );
    }

    #[test]
    fn repeats_and_holds() {
        let e = parse("5+3x3/10:Right, 7:enter").unwrap();
        let downs: Vec<(u64, u32)> = e
            .iter()
            .filter(|e| e.down)
            .map(|e| (e.frame, e.key))
            .collect();
        assert_eq!(downs, [(5, 39), (7, 13), (15, 39), (25, 39)]);
        let ups: Vec<u64> = e
            .iter()
            .filter(|e| !e.down && e.key == 39)
            .map(|e| e.frame)
            .collect();
        assert_eq!(ups, [8, 18, 28]);
    }

    #[test]
    fn letters_and_bad_items() {
        assert_eq!(parse("1:a").unwrap()[0].key, 65);
        assert!(parse("1:nokey").is_err());
        assert!(parse("z").is_err());
        assert!(parse("1x3:z").is_err());
        assert!(parse("q:z").is_err());
    }
}
