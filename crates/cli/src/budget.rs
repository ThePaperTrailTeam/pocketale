//! Reads the size budget. The binary holds a copy of `budget.toml` from the
//! repository root, so the budget travels with the tool.

use serde::Deserialize;

/// The text of `budget.toml` at build time.
pub const BUDGET_TOML: &str = include_str!("../../../budget.toml");

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Budget {
    pub limit: u64,
    pub categories: Categories,
    pub music: Music,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Categories {
    pub engine: u64,
    pub graphics: u64,
    pub code_rooms_text: u64,
    pub sound_effects: u64,
    pub music: u64,
    pub margin: u64,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Music {
    pub min_bitrate: u32,
}

impl Budget {
    pub fn parse(text: &str) -> Result<Budget, String> {
        let budget: Budget = toml::from_str(text).map_err(|e| e.to_string())?;
        let c = &budget.categories;
        let sum = c.engine + c.graphics + c.code_rooms_text + c.sound_effects + c.music + c.margin;
        if sum > budget.limit {
            return Err(format!(
                "the categories add up to {sum} bytes, which is more than the limit of {}",
                budget.limit
            ));
        }
        Ok(budget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "
limit = 100
[categories]
engine = 10
graphics = 20
code_rooms_text = 10
sound_effects = 10
music = 40
margin = 10
[music]
min_bitrate = 12_000
";

    #[test]
    fn parses_a_budget() {
        let b = Budget::parse(SMALL).unwrap();
        assert_eq!(b.limit, 100);
        assert_eq!(b.categories.music, 40);
        assert_eq!(b.music.min_bitrate, 12_000);
    }

    #[test]
    fn categories_above_the_limit_are_an_error() {
        let text = SMALL.replace("music = 40", "music = 41");
        assert!(
            Budget::parse(&text)
                .unwrap_err()
                .contains("more than the limit")
        );
    }

    #[test]
    fn the_budget_in_the_binary_parses() {
        // This asks the code to accept the file that it ships with. It does
        // not test any value in the file.
        assert!(Budget::parse(BUDGET_TOML).is_ok());
    }
}
