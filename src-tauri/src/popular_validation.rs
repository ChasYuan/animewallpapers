//! 仅smoke：有限热门的四周期／四分级窄窗观察，不记录图片身份或正文。
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Case {
    pub period: String,
    pub rating: String,
    pub posts: usize,
    pub visited: usize,
    pub width: u32,
    pub dpr: f64,
    pub horizontal_overflow: bool,
}

pub fn valid(cases: &[Case], complete: bool) -> bool {
    let mut seen = std::collections::HashSet::new();
    cases.len() <= 16
        && (!complete || cases.len() == 16)
        && cases.iter().all(|case| {
            matches!(case.period.as_str(), "recent" | "day" | "week" | "month")
                && matches!(
                    case.rating.as_str(),
                    "all" | "safe" | "questionable" | "explicit"
                )
                && case.posts <= 40
                && case.visited == case.posts
                && (240..=410).contains(&case.width)
                && case.dpr.is_finite()
                && (0.5..=4.0).contains(&case.dpr)
                && !case.horizontal_overflow
                && seen.insert((&case.period, &case.rating))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matrix_requires_all_unique_pairs_and_full_bounded_window_coverage() {
        let mut cases = Vec::new();
        for period in ["recent", "day", "week", "month"] {
            for rating in ["all", "safe", "questionable", "explicit"] {
                cases.push(Case {
                    period: period.into(),
                    rating: rating.into(),
                    posts: 0,
                    visited: 0,
                    width: 400,
                    dpr: 1.5,
                    horizontal_overflow: false,
                });
            }
        }
        assert!(valid(&cases, true));
        cases[0].width = 266;
        assert!(valid(&cases, true));
        cases[0].dpr = f64::NAN;
        assert!(!valid(&cases, true));
        cases[0].dpr = 1.5;
        assert!(!valid(&cases[..15], true));
        assert!(valid(&cases[..15], false));
        cases[0].posts = 1;
        assert!(!valid(&cases, true));
        cases[0].visited = 1;
        assert!(valid(&cases, true));
        cases[0].posts = 41;
        cases[0].visited = 41;
        assert!(!valid(&cases, true));
        cases[0].posts = 1;
        cases[0].visited = 1;
        cases[0].width = 1200;
        assert!(!valid(&cases, true));
        cases[0].width = 400;
        cases[0].horizontal_overflow = true;
        assert!(!valid(&cases, true));
        cases[0].horizontal_overflow = false;
        cases[0].rating = "safe".into();
        assert!(!valid(&cases, true));
    }
}
