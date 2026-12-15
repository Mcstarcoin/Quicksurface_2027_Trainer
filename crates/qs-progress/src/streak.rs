//! Daily study streak with one free "freeze" per ISO week.
//!
//! Days are calendar dates in the learner's local time at the moment they
//! studied. A missed day is covered by a freeze if no other freeze has been
//! used in that day's ISO week (Monday to Sunday). If any missed day cannot be
//! covered, the streak starts again at 1.

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Streak {
    /// Length of the streak that ended on `last_day`.
    pub current: u32,
    pub best: u32,
    pub last_day: Option<NaiveDate>,
    /// Missed days that a freeze covered.
    #[serde(default)]
    pub freezes_used: BTreeSet<NaiveDate>,
}

/// What registering a study day did to the streak.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreakOutcome {
    /// Same day as before (or an earlier date, e.g. after flying west).
    Unchanged,
    /// The first study day ever.
    Started,
    /// The streak grew by one; `freezes` lists missed days a freeze covered.
    Extended { freezes: Vec<NaiveDate> },
    /// Days were missed and could not be covered; the streak is 1 again.
    Reset { previous: u32 },
}

fn week_key(d: NaiveDate) -> (i32, u32) {
    let w = d.iso_week();
    (w.year(), w.week())
}

/// Days strictly between `a` and `b`.
fn days_between(a: NaiveDate, b: NaiveDate) -> Vec<NaiveDate> {
    let mut out = Vec::new();
    let mut d = a + Duration::days(1);
    while d < b {
        out.push(d);
        d += Duration::days(1);
    }
    out
}

impl Streak {
    /// Record that the learner studied on `day`.
    pub fn register_day(&mut self, day: NaiveDate) -> StreakOutcome {
        let outcome = match self.last_day {
            None => {
                self.current = 1;
                StreakOutcome::Started
            }
            Some(last) if day <= last => return StreakOutcome::Unchanged,
            Some(last) => {
                let gap = days_between(last, day);
                if gap.is_empty() {
                    self.current += 1;
                    StreakOutcome::Extended { freezes: vec![] }
                } else if self.can_cover(&gap) {
                    self.freezes_used.extend(gap.iter().copied());
                    self.current += 1;
                    StreakOutcome::Extended { freezes: gap }
                } else {
                    let previous = self.current;
                    self.current = 1;
                    StreakOutcome::Reset { previous }
                }
            }
        };
        self.last_day = Some(day);
        self.best = self.best.max(self.current);
        outcome
    }

    fn can_cover(&self, gap: &[NaiveDate]) -> bool {
        let mut weeks: BTreeSet<(i32, u32)> =
            self.freezes_used.iter().map(|d| week_key(*d)).collect();
        gap.iter().all(|d| weeks.insert(week_key(*d)))
    }

    /// The streak as it stands on `today`, before studying today.
    /// It is 0 when the days missed so far can no longer be covered.
    pub fn current_on(&self, today: NaiveDate) -> u32 {
        match self.last_day {
            None => 0,
            Some(last) if today <= last + Duration::days(1) => self.current,
            Some(last) if self.can_cover(&days_between(last, today)) => self.current,
            Some(_) => 0,
        }
    }

    /// Whether this week's freeze is still unused.
    pub fn freeze_available(&self, today: NaiveDate) -> bool {
        let wk = week_key(today);
        !self.freezes_used.iter().any(|d| week_key(*d) == wk)
    }

    /// Rebuild a streak from a set of study days (used after merging).
    pub fn replay<I: IntoIterator<Item = NaiveDate>>(days: I) -> Self {
        let mut s = Streak::default();
        let mut sorted: Vec<NaiveDate> = days.into_iter().collect();
        sorted.sort();
        sorted.dedup();
        for d in sorted {
            s.register_day(d);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn consecutive_days_extend() {
        let mut s = Streak::default();
        assert_eq!(s.register_day(d(2026, 12, 14)), StreakOutcome::Started);
        assert_eq!(s.register_day(d(2026, 12, 14)), StreakOutcome::Unchanged);
        assert_eq!(
            s.register_day(d(2026, 12, 15)),
            StreakOutcome::Extended { freezes: vec![] }
        );
        assert_eq!(s.current, 2);
        assert_eq!(s.best, 2);
    }

    #[test]
    fn one_missed_day_uses_freeze() {
        let mut s = Streak::default();
        s.register_day(d(2026, 12, 14)); // Monday
        let out = s.register_day(d(2026, 12, 16));
        assert_eq!(
            out,
            StreakOutcome::Extended {
                freezes: vec![d(2026, 12, 15)]
            }
        );
        assert_eq!(s.current, 2);
        assert!(!s.freeze_available(d(2026, 12, 17)));
    }

    #[test]
    fn second_miss_in_same_week_resets() {
        let mut s = Streak::default();
        s.register_day(d(2026, 12, 14));
        s.register_day(d(2026, 12, 16)); // freeze on Tue 15th
        let out = s.register_day(d(2026, 12, 18)); // missed Thu 17th, same week
        assert_eq!(out, StreakOutcome::Reset { previous: 2 });
        assert_eq!(s.current, 1);
        assert_eq!(s.best, 2);
    }

    #[test]
    fn freeze_refills_next_week() {
        let mut s = Streak::default();
        s.register_day(d(2026, 12, 14));
        s.register_day(d(2026, 12, 16)); // freeze week 51
        for day in 17..=21 {
            s.register_day(d(2026, 12, day));
        }
        // Sunday 20th was studied; miss Tuesday 22nd (week 52).
        assert!(s.freeze_available(d(2026, 12, 22)));
        let out = s.register_day(d(2026, 12, 23));
        assert_eq!(
            out,
            StreakOutcome::Extended {
                freezes: vec![d(2026, 12, 22)]
            }
        );
        assert_eq!(s.current, 8);
    }

    #[test]
    fn two_missed_days_across_a_week_boundary_use_two_freezes() {
        let mut s = Streak::default();
        s.register_day(d(2026, 12, 19)); // Saturday
                                         // Missed Sunday 20th (week 51) and Monday 21st (week 52).
        let out = s.register_day(d(2026, 12, 22));
        assert_eq!(
            out,
            StreakOutcome::Extended {
                freezes: vec![d(2026, 12, 20), d(2026, 12, 21)]
            }
        );
        assert_eq!(s.current, 2);
    }

    #[test]
    fn two_missed_days_in_one_week_reset() {
        let mut s = Streak::default();
        s.register_day(d(2026, 12, 14));
        s.register_day(d(2026, 12, 15));
        let out = s.register_day(d(2026, 12, 18));
        assert_eq!(out, StreakOutcome::Reset { previous: 2 });
    }

    #[test]
    fn current_on_shows_broken_streak_as_zero() {
        let mut s = Streak::default();
        s.register_day(d(2026, 12, 14));
        s.register_day(d(2026, 12, 15));
        assert_eq!(s.current_on(d(2026, 12, 15)), 2);
        assert_eq!(s.current_on(d(2026, 12, 16)), 2); // still time today
        assert_eq!(s.current_on(d(2026, 12, 17)), 2); // 16th can be frozen
        assert_eq!(s.current_on(d(2026, 12, 18)), 0); // 16th and 17th, same week
    }

    #[test]
    fn year_boundary() {
        let mut s = Streak::default();
        s.register_day(d(2026, 12, 31));
        s.register_day(d(2027, 1, 1));
        assert_eq!(s.current, 2);
    }

    #[test]
    fn replay_matches_live_registration() {
        let days = [
            d(2026, 12, 14),
            d(2026, 12, 16),
            d(2026, 12, 17),
            d(2026, 12, 15),
        ];
        let s = Streak::replay(days);
        assert_eq!(s.current, 4);
        assert!(s.freezes_used.is_empty());
    }
}
