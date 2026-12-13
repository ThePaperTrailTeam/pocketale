//! Maps window keys to the key codes of GameMaker (Windows virtual keys).

use miniquad::KeyCode;

/// The GameMaker key code of a key, or `None` for a key the game does not
/// use.
pub fn gm_key(k: KeyCode) -> Option<u32> {
    Some(match k {
        KeyCode::Left => 37,
        KeyCode::Up => 38,
        KeyCode::Right => 39,
        KeyCode::Down => 40,
        KeyCode::Enter | KeyCode::KpEnter => 13,
        KeyCode::Escape => 27,
        KeyCode::Space => 32,
        KeyCode::Backspace => 8,
        KeyCode::LeftShift | KeyCode::RightShift => 16,
        KeyCode::LeftControl | KeyCode::RightControl => 17,
        KeyCode::F4 => 115,
        KeyCode::Z => 90,
        KeyCode::X => 88,
        KeyCode::C => 67,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_and_action_keys_map_to_virtual_keys() {
        assert_eq!(gm_key(KeyCode::Left), Some(37));
        assert_eq!(gm_key(KeyCode::Down), Some(40));
        assert_eq!(gm_key(KeyCode::Z), Some(90));
        assert_eq!(gm_key(KeyCode::Enter), Some(13));
        assert_eq!(gm_key(KeyCode::Q), None);
    }
}
