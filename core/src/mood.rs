//! The mood of the mascot and the order in which its expressions show up.

use crate::t;

/// The mood of the mascot follows the money there is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Sad,
    Grumpy,
    Happy,
    Rich,
}

/// Cents from which it is worried, fine and rich, always in
/// ascending order. Below the first goal, it is broke.
pub type Goals = [i64; 3];

pub const DEFAULT_GOALS: Goals = [50_000, 100_000, 200_000];

/// The round values the sliders go through, in cents: from 10 to 1 million.
pub fn steps() -> Vec<i64> {
    let mut v: Vec<i64> = (0..5).flat_map(|n| [10, 15, 20, 25, 30, 40, 50, 60, 75].map(|x| x * 10_i64.pow(n) * 100)).collect();
    v.push(100_000_000);
    v
}

/// Where the value sits on the slider, from 0 to 1. Every step takes the same space.
pub fn place(amount: i64) -> f32 {
    let d = steps();
    let i = d.partition_point(|x| *x < amount);
    let end = (d.len() - 1) as f32;
    match i {
        0 => 0.0,
        i if i == d.len() => 1.0,
        i => ((i - 1) as f32 + (amount - d[i - 1]) as f32 / (d[i] - d[i - 1]) as f32) / end,
    }
}

/// The round value closest to a point of the slider.
pub fn value_at(place: f32) -> i64 {
    let d = steps();
    d[(place.clamp(0.0, 1.0) * (d.len() - 1) as f32).round() as usize]
}

/// Sets goal `index` to `amount`. The others only move if they have to give way, so
/// the order is never lost.
pub fn set_goal(goals: Goals, index: usize, amount: i64) -> Goals {
    let (d, mut m) = (steps(), goals);
    let end = d.len() - 1;
    m[index] = amount.clamp(d[index], d[end - (2 - index)]);
    for i in index + 1..3 {
        if m[i] <= m[i - 1] {
            m[i] = d.iter().copied().find(|x| *x > m[i - 1]).unwrap_or(d[end]);
        }
    }
    for i in (0..index).rev() {
        if m[i] >= m[i + 1] {
            m[i] = d.iter().rev().copied().find(|x| *x < m[i + 1]).unwrap_or(d[0]);
        }
    }
    m
}

/// Goals from a file or the database: out of order, the defaults apply.
pub fn valid_goals(m: &[i64]) -> Goals {
    match m {
        [a, b, c] if 0 < *a && a < b && b < c => [*a, *b, *c],
        _ => DEFAULT_GOALS,
    }
}

impl Mood {
    pub const EVERY: [Mood; 4] = [Mood::Sad, Mood::Grumpy, Mood::Happy, Mood::Rich];

    pub fn from(cents: i64, goals: &Goals) -> Self {
        Self::EVERY[goals.iter().filter(|m| cents >= **m).count()]
    }
    /// Name of its image files.
    pub fn id(self) -> &'static str {
        match self {
            Mood::Sad => "sad",
            Mood::Grumpy => "grumpy",
            Mood::Happy => "happy",
            Mood::Rich => "rich",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Mood::Sad => t!("Broke"),
            Mood::Grumpy => t!("Tight"),
            Mood::Happy => t!("Doing fine"),
            Mood::Rich => t!("Loaded"),
        }
    }
    /// How much it takes to reach the next mood.
    pub fn next(self, goals: &Goals) -> Option<i64> {
        goals.get(self as usize).copied()
    }
    /// Repeating sequence of expressions: (frame of the sheet, seconds on screen).
    /// 0 looks ahead · 1 to 5 closes the eyes · 6 to 8 looks left ·
    /// 9 to 11 looks right · 12 to 15 is the special expression of each mood.
    pub fn scenes(self) -> &'static [&'static [(u32, f32)]] {
        const Q: f32 = 0.045;
        const BLINK: &[(u32, f32)] = &[(1, 0.03), (3, 0.03), (4, 0.03), (5, 0.07), (4, 0.035), (2, 0.035), (1, 0.035)];
        const GLANCE_LEFT: &[(u32, f32)] = &[(6, Q), (7, Q), (8, 0.9), (7, Q), (6, Q)];
        const GLANCE_RIGHT: &[(u32, f32)] = &[(9, Q), (10, Q), (11, 0.9), (10, Q), (9, Q)];
        match self {
            // sighs, blinks heavily and drops a tear
            Mood::Sad => &[
                &[(0, 1.6)],
                &[(1, 0.07), (2, 0.07), (3, 0.07), (4, 0.09), (5, 0.45), (4, 0.09), (3, 0.08), (2, 0.08), (1, 0.08)],
                &[(0, 1.2)], GLANCE_LEFT, &[(0, 0.8)], BLINK, &[(0, 0.7)],
                &[(12, 0.5), (13, 0.16), (14, 0.16), (15, 0.35)],
                BLINK, &[(0, 0.9)], GLANCE_RIGHT,
            ],
            // glares and huffs
            Mood::Grumpy => &[
                &[(0, 1.5)], BLINK, &[(0, 0.5)], GLANCE_LEFT, GLANCE_RIGHT, &[(0, 0.9)], BLINK, &[(0, 0.4)],
                &[(12, 0.09), (13, 0.09), (14, 0.09), (15, 0.9), (14, 0.09), (13, 0.09), (12, 0.09)],
            ],
            // dances, looks around and bursts out laughing
            Mood::Happy => &[
                &[(0, 1.4)], BLINK, &[(0, 0.8)], GLANCE_LEFT, &[(0, 0.5)], GLANCE_RIGHT, &[(0, 0.4)], BLINK, &[(0, 0.5)],
                &[(12, Q), (13, Q), (14, 0.07), (15, 1.3), (14, 0.07), (13, Q), (12, Q)],
            ],
            // relaxed: blinks slowly, looks sideways and opens a smile
            Mood::Rich => &[
                &[(0, 1.8)],
                &[(1, 0.05), (2, 0.05), (3, 0.05), (4, 0.06), (5, 0.35), (4, 0.06), (3, 0.05), (2, 0.05), (1, 0.05)],
                &[(0, 1.0)], GLANCE_LEFT, &[(0, 0.6)], BLINK, &[(0, 0.6)], GLANCE_RIGHT, &[(0, 0.3)],
                &[(12, Q), (13, Q), (14, Q), (15, 1.4), (14, Q), (13, Q), (12, Q)],
            ],
        }
    }

    /// Expression at moment `t` after the entrance.
    pub fn frame(self, t: f32) -> u32 {
        let every = || self.scenes().iter().flat_map(|c| c.iter());
        let mut t = t.max(0.0) % every().map(|q| q.1).sum::<f32>();
        for &(n, lasts) in every() {
            if t < lasts {
                return n;
            }
            t -= lasts;
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mood_follows_the_money() {
        for (v, h) in [
            (-100, Mood::Sad),
            (49_999, Mood::Sad),
            (50_000, Mood::Grumpy),
            (100_000, Mood::Happy),
            (199_999, Mood::Happy),
            (200_000, Mood::Rich),
        ] {
            assert_eq!(Mood::from(v, &DEFAULT_GOALS), h, "{v}");
            assert!(h.next(&DEFAULT_GOALS).is_none_or(|m| Mood::from(m, &DEFAULT_GOALS) != h && v < m));
        }
        let mine = [250_000, 500_000, 1_000_000];
        assert_eq!(Mood::from(365_411, &mine), Mood::Grumpy);
        assert_eq!(Mood::from(1_000_000, &mine), Mood::Rich);
    }

    #[test]
    fn goals_never_get_out_of_order() {
        let d = steps();
        assert!(d.windows(2).all(|w| w[0] < w[1]));
        assert!(d.iter().all(|v| value_at(place(*v)) == *v));
        assert_eq!((place(-9), place(i64::MAX)), (0.0, 1.0));
        assert!(place(120_000) > place(100_000) && place(120_000) < place(150_000));
        for home in [DEFAULT_GOALS, [d[0], d[1], d[2]], [d[d.len() - 3], d[d.len() - 2], d[d.len() - 1]]] {
            for index in 0..3 {
                for v in d.iter().copied().chain([-5, 0, 1, 123_456, i64::MAX]) {
                    let m = set_goal(home, index, v);
                    assert_eq!(valid_goals(&m), m, "{home:?} {index} {v}");
                }
            }
        }
        assert_eq!(set_goal(DEFAULT_GOALS, 2, 1_000_000), [50_000, 100_000, 1_000_000], "the ones not in the way stay");
        assert_eq!(set_goal(DEFAULT_GOALS, 0, 250_000), [250_000, 300_000, 400_000], "pushes the ones above");
        assert_eq!(set_goal(DEFAULT_GOALS, 2, 40_000), [25_000, 30_000, 40_000], "and the ones below");
        assert_eq!(valid_goals(&[3, 2, 1]), DEFAULT_GOALS);
    }

    #[test]
    fn every_expression_repeats() {
        for h in Mood::EVERY {
            let seen: Vec<u32> = (0..2500).map(|i| h.frame(i as f32 * 0.01)).collect();
            assert!((0..16).all(|n| seen.contains(&n)), "{h:?}: an expression is missing");
            assert_eq!(h.frame(0.0), 0);
        }
    }
}
