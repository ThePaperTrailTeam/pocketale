//! Text files and ini files. The game writes its saves with these. The
//! runtime keeps the files in memory. The host writes them to the save
//! folder of the OS and reads them back at start.

use std::collections::BTreeMap;

use pocketale_vm::{Ctx, Value};

use crate::{game::Game, state::IniSections};

type R = Result<Value, String>;

fn text(a: &[Value], i: usize) -> String {
    a.get(i).map(|v| v.to_string()).unwrap_or_default()
}

fn int(a: &[Value], i: usize) -> Result<i64, String> {
    a.get(i)
        .and_then(|v| v.as_int())
        .ok_or_else(|| format!("argument {i} is not a number"))
}

fn zero() -> R {
    Ok(Value::Real(0.0))
}

/// Parses ini text into sections of keys.
pub fn parse_ini(s: &str) -> IniSections {
    let mut out: IniSections = BTreeMap::new();
    let mut section = String::new();
    for line in s.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_string();
        } else if let Some((k, v)) = line.split_once('=') {
            let v = v.trim().trim_matches('"').to_string();
            out.entry(section.clone())
                .or_default()
                .insert(k.trim().to_string(), v);
        }
    }
    out
}

pub fn write_ini(sections: &IniSections) -> String {
    let mut s = String::new();
    for (name, keys) in sections {
        s.push_str(&format!("[{name}]\r\n"));
        for (k, v) in keys {
            s.push_str(&format!("{k}=\"{v}\"\r\n"));
        }
    }
    s
}

pub fn call(g: &mut Game, _ctx: Ctx, name: &str, a: &[Value]) -> Option<R> {
    let st = &mut g.state;
    Some(match name {
        "file_exists" => Ok(Value::bool(st.files.contains_key(&text(a, 0)))),
        "file_delete" => {
            st.files.remove(&text(a, 0));
            zero()
        }
        "file_rename" => {
            if let Some(v) = st.files.remove(&text(a, 0)) {
                st.files.insert(text(a, 1), v);
            }
            zero()
        }
        "file_text_open_read" => {
            let name = text(a, 0);
            match st.files.get(&name) {
                Some(content) => {
                    let lines = content
                        .split('\n')
                        .map(|l| l.trim_end_matches('\r').to_string())
                        .collect();
                    let h = st.next_file;
                    st.next_file += 1;
                    st.open_files.insert(h, (name, lines, 0, false));
                    Ok(Value::Real(h as f64))
                }
                None => Ok(Value::Real(-1.0)),
            }
        }
        "file_text_open_write" => {
            let h = st.next_file;
            st.next_file += 1;
            st.open_files
                .insert(h, (text(a, 0), vec![String::new()], 0, true));
            Ok(Value::Real(h as f64))
        }
        "file_text_close" => int(a, 0).map(|h| {
            if let Some((name, lines, _, write)) = st.open_files.remove(&(h as i32))
                && write
            {
                st.files.insert(name, lines.join("\r\n"));
            }
            Value::Real(0.0)
        }),
        "file_text_write_string" | "file_text_write_real" => int(a, 0).map(|h| {
            if let Some((_, lines, _, true)) = st.open_files.get_mut(&(h as i32)) {
                let v = match name {
                    "file_text_write_real" => format!("{} ", text(a, 1)),
                    _ => text(a, 1),
                };
                if let Some(last) = lines.last_mut() {
                    last.push_str(&v);
                }
            }
            Value::Real(0.0)
        }),
        "file_text_writeln" => int(a, 0).map(|h| {
            if let Some((_, lines, _, true)) = st.open_files.get_mut(&(h as i32)) {
                lines.push(String::new());
            }
            Value::Real(0.0)
        }),
        "file_text_read_string" | "file_text_read_real" => int(a, 0).map(|h| {
            let Some((_, lines, pos, false)) = st.open_files.get_mut(&(h as i32)) else {
                return Value::Real(0.0);
            };
            let line = lines.get(*pos).cloned().unwrap_or_default();
            if name == "file_text_read_real" {
                Value::Real(
                    line.trim()
                        .split(' ')
                        .next()
                        .and_then(|t| t.parse().ok())
                        .unwrap_or(0.0),
                )
            } else {
                Value::str(&line)
            }
        }),
        "file_text_readln" => int(a, 0).map(|h| {
            if let Some((_, _, pos, false)) = st.open_files.get_mut(&(h as i32)) {
                *pos += 1;
            }
            Value::Real(0.0)
        }),
        "file_text_eof" => int(a, 0).map(|h| {
            let eof = st
                .open_files
                .get(&(h as i32))
                .is_none_or(|(_, lines, pos, _)| *pos >= lines.len());
            Value::bool(eof)
        }),
        "ini_open" => {
            let name = text(a, 0);
            let sections = st
                .files
                .get(&name)
                .map(|s| parse_ini(s))
                .unwrap_or_default();
            st.ini = Some((name, sections));
            zero()
        }
        "ini_open_from_string" => {
            st.ini = Some((String::new(), parse_ini(&text(a, 0))));
            zero()
        }
        "ini_close" => {
            let out = st.ini.take().map(|(name, s)| (name, write_ini(&s)));
            if let Some((name, s)) = out {
                if !name.is_empty() {
                    st.files.insert(name, s.clone());
                }
                Ok(Value::str(&s))
            } else {
                Ok(Value::str(""))
            }
        }
        "ini_section_exists" => Ok(Value::bool(
            st.ini
                .as_ref()
                .is_some_and(|(_, s)| s.contains_key(&text(a, 0))),
        )),
        "ini_read_string" | "ini_read_real" => {
            let v = st
                .ini
                .as_ref()
                .and_then(|(_, s)| s.get(&text(a, 0))?.get(&text(a, 1)).cloned());
            Ok(match (name, v) {
                ("ini_read_real", Some(v)) => Value::Real(v.parse().unwrap_or(0.0)),
                ("ini_read_string", Some(v)) => Value::str(&v),
                (_, None) => a.get(2).cloned().unwrap_or_default(),
                _ => Value::Real(0.0),
            })
        }
        "ini_write_string" | "ini_write_real" => {
            if let Some((_, s)) = st.ini.as_mut() {
                s.entry(text(a, 0))
                    .or_default()
                    .insert(text(a, 1), text(a, 2));
            }
            zero()
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_text_round_trip() {
        let s = parse_ini("[General]\r\nName=\"Ana\"\r\nTime=\"12\"\r\n");
        assert_eq!(s["General"]["Name"], "Ana");
        assert_eq!(parse_ini(&write_ini(&s)), s);
    }
}
