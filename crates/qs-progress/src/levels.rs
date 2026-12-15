//! Level curve and level titles.
//!
//! Going from level `n` to level `n + 1` takes `round(100 × n^1.5)` XP, so
//! level 2 starts at 100 XP, level 3 at 383 XP and level 4 at 903 XP.

use serde::{Deserialize, Serialize};

/// Titles and the level they start at.
pub const TITLES: &[(u32, &str)] = &[
    (1, "Point Cloud Rookie"),
    (3, "Mesh Wrangler"),
    (5, "Sketch Artist"),
    (7, "Surface Sculptor"),
    (9, "CAD Craftsman"),
    (12, "Reverse Engineering Legend"),
];

/// XP needed to go from `level` to `level + 1`.
pub fn xp_to_advance(level: u32) -> u64 {
    (100.0 * f64::from(level.max(1)).powf(1.5)).round() as u64
}

/// Total XP at which `level` starts (level 1 starts at 0).
pub fn xp_for_level(level: u32) -> u64 {
    (1..level.max(1)).map(xp_to_advance).sum()
}

/// The level reached with `xp` total XP.
pub fn level_for_xp(xp: u64) -> u32 {
    let mut level = 1;
    let mut next = xp_to_advance(1);
    while xp >= next {
        level += 1;
        next += xp_to_advance(level);
    }
    level
}

pub fn title_for_level(level: u32) -> &'static str {
    TITLES
        .iter()
        .rev()
        .find(|(start, _)| level >= *start)
        .map(|(_, t)| *t)
        .unwrap_or(TITLES[0].1)
}

/// Everything the window needs to draw the XP bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelInfo {
    pub level: u32,
    pub title: String,
    pub xp: u64,
    /// Total XP where this level started.
    pub level_start_xp: u64,
    /// Total XP where the next level starts.
    pub next_level_xp: u64,
}

impl LevelInfo {
    pub fn for_xp(xp: u64) -> Self {
        let level = level_for_xp(xp);
        Self {
            level,
            title: title_for_level(level).to_string(),
            xp,
            level_start_xp: xp_for_level(level),
            next_level_xp: xp_for_level(level + 1),
        }
    }

    /// 0.0 to 1.0 through the current level.
    pub fn fraction(&self) -> f32 {
        let span = (self.next_level_xp - self.level_start_xp).max(1) as f32;
        (self.xp - self.level_start_xp) as f32 / span
    }

    pub fn xp_to_next(&self) -> u64 {
        self.next_level_xp - self.xp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_matches_plan() {
        assert_eq!(xp_to_advance(1), 100);
        assert_eq!(xp_to_advance(2), 283);
        assert_eq!(xp_to_advance(3), 520);
        assert_eq!(xp_to_advance(4), 800);
        assert_eq!(xp_for_level(1), 0);
        assert_eq!(xp_for_level(2), 100);
        assert_eq!(xp_for_level(3), 383);
        assert_eq!(xp_for_level(4), 903);
    }

    #[test]
    fn level_boundaries() {
        assert_eq!(level_for_xp(0), 1);
        assert_eq!(level_for_xp(99), 1);
        assert_eq!(level_for_xp(100), 2);
        assert_eq!(level_for_xp(382), 2);
        assert_eq!(level_for_xp(383), 3);
        for level in 1..30 {
            assert_eq!(level_for_xp(xp_for_level(level)), level);
            assert_eq!(level_for_xp(xp_for_level(level + 1) - 1), level);
        }
    }

    #[test]
    fn titles() {
        assert_eq!(title_for_level(1), "Point Cloud Rookie");
        assert_eq!(title_for_level(2), "Point Cloud Rookie");
        assert_eq!(title_for_level(3), "Mesh Wrangler");
        assert_eq!(title_for_level(6), "Sketch Artist");
        assert_eq!(title_for_level(7), "Surface Sculptor");
        assert_eq!(title_for_level(12), "Reverse Engineering Legend");
        assert_eq!(title_for_level(40), "Reverse Engineering Legend");
    }

    #[test]
    fn level_info_bar() {
        let info = LevelInfo::for_xp(241);
        assert_eq!(info.level, 2);
        assert_eq!(info.level_start_xp, 100);
        assert_eq!(info.next_level_xp, 383);
        assert_eq!(info.xp_to_next(), 142);
        assert!((info.fraction() - 141.0 / 283.0).abs() < 1e-6);
    }
}
