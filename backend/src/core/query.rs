use super::{AppError, Rating, Site};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Range<T> {
    pub min: Option<T>,
    pub max: Option<T>,
}

impl<T: Copy + PartialOrd> Range<T> {
    fn valid(&self, allowed: impl Fn(T) -> bool) -> bool {
        (self.min.is_some() || self.max.is_some())
            && self.min.is_none_or(&allowed)
            && self.max.is_none_or(allowed)
            && match (self.min, self.max) {
                (Some(min), Some(max)) => min <= max,
                _ => true,
            }
    }
}

// 站点 ratio 查询以三位小数为单位；从十进制文本转整数，避免浮点乘法舍入。
pub fn aspect_units(value: f64) -> Option<u64> {
    if !value.is_finite() || !(0.01..=100.0).contains(&value) {
        return None;
    }
    let decimal = value.to_string();
    let (whole, fraction) = decimal.split_once('.').unwrap_or((&decimal, ""));
    if fraction.len() > 3 {
        return None;
    }
    let whole: u64 = whole.parse().ok()?;
    let fraction: u64 = format!("{fraction:0<3}").parse().ok()?;
    Some(whole * 1000 + fraction)
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Latest,
    Score,
    Area,
    Ratio,
    Random,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Asc,
    #[default]
    Desc,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CalendarPeriod {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct CalendarDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl CalendarDate {
    fn valid(self) -> bool {
        let leap = self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400));
        let days = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return false,
        };
        (1970..=9999).contains(&self.year) && self.day > 0 && self.day <= days
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Discovery {
    Latest {},
    Random {},
    Recent {
        hours: u8,
    },
    Calendar {
        period: CalendarPeriod,
        date: CalendarDate,
    },
    RankedPeriod {
        period: CalendarPeriod,
        date: CalendarDate,
    },
}

impl Default for Discovery {
    fn default() -> Self {
        Self::Latest {}
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    pub site: Site,
    pub rating: Rating,
    pub page: u32,
    pub limit: u32,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub excluded_tags: Vec<String>,
    #[serde(default)]
    pub width: Option<Range<u32>>,
    #[serde(default)]
    pub height: Option<Range<u32>>,
    #[serde(default)]
    pub aspect_ratio: Option<Range<f64>>,
    #[serde(default)]
    pub aggregate_score: Option<Range<i64>>,
    #[serde(default)]
    pub sort: Sort,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_range: Option<Range<CalendarDate>>,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub discovery: Discovery,
}

pub fn valid_uploader(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with(['-', '~'])
        && !name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || ":*~\"\\".contains(c))
}

// 与源站 Tag::ParseMethods 的元标签前缀一致，冒号本身也用于作品标签。
pub fn literal_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 128
        && !tag.starts_with(['-', '~'])
        && !tag
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "*~\"\\".contains(c))
        && !tag.split_once(':').is_some_and(|(key, _)| {
            matches!(
                key.to_ascii_lowercase().as_str(),
                "ratio"
                    | "unlocked"
                    | "deleted"
                    | "ext"
                    | "user"
                    | "sub"
                    | "vote"
                    | "fav"
                    | "md5"
                    | "rating"
                    | "width"
                    | "height"
                    | "mpixels"
                    | "score"
                    | "source"
                    | "id"
                    | "date"
                    | "pool"
                    | "parent"
                    | "order"
                    | "change"
                    | "holds"
                    | "pending"
                    | "shown"
                    | "limit"
            )
        })
}

impl SearchSpec {
    pub fn new(site: Site, rating: Rating, page: u32, limit: u32) -> Self {
        Self {
            uploader: None,
            site,
            rating,
            page,
            limit,
            tags: Vec::new(),
            excluded_tags: Vec::new(),
            width: None,
            height: None,
            aspect_ratio: None,
            aggregate_score: None,
            sort: Sort::Latest,
            date_range: None,
            direction: Direction::Desc,
            discovery: Discovery::Latest {},
        }
    }

    pub fn validate(&self) -> Result<(), AppError> {
        let invalid = || AppError::new("invalid_input", "查询条件无效或超出允许范围");
        if self
            .uploader
            .as_ref()
            .is_some_and(|name| !valid_uploader(name))
            || (self.uploader.is_some() && !matches!(self.discovery, Discovery::Latest {}))
        {
            return Err(invalid());
        }
        if self.page == 0 || self.page > 1000 || self.limit == 0 || self.limit > 48 {
            return Err(invalid());
        }
        if self.tags.len() + self.excluded_tags.len() > 20 {
            return Err(invalid());
        }
        for tag in self.tags.iter().chain(&self.excluded_tags) {
            // 标签只表达字面名称，元标签／操作符必须来自独立结构字段。
            if !literal_tag(tag) {
                return Err(invalid());
            }
        }
        if self.tags.iter().any(|tag| self.excluded_tags.contains(tag)) {
            return Err(invalid());
        }
        if self
            .width
            .as_ref()
            .is_some_and(|range| !range.valid(|v| (1..=100_000).contains(&v)))
            || self
                .height
                .as_ref()
                .is_some_and(|range| !range.valid(|v| (1..=100_000).contains(&v)))
            || self
                .aspect_ratio
                .as_ref()
                .is_some_and(|range| !range.valid(|v| aspect_units(v).is_some()))
            || self.aggregate_score.as_ref().is_some_and(|range| {
                !range.valid(|v| (-1_000_000_000..=1_000_000_000).contains(&v))
            })
        {
            return Err(invalid());
        }
        if self
            .date_range
            .as_ref()
            .is_some_and(|range| !range.valid(CalendarDate::valid))
            || (self.date_range.is_some()
                && !matches!(self.discovery, Discovery::Latest {} | Discovery::Random {}))
            || (self.sort == Sort::Random && self.direction != Direction::Desc)
        {
            return Err(invalid());
        }
        match self.discovery {
            Discovery::Latest {} => {}
            Discovery::RankedPeriod { date, .. }
                if date.valid()
                    && self.sort == Sort::Score
                    && self.direction == Direction::Desc => {}
            Discovery::Random {}
                if self.page == 1
                    && matches!(self.sort, Sort::Latest | Sort::Random)
                    && self.direction == Direction::Desc => {}
            Discovery::Recent { hours: 24 } | Discovery::Calendar { .. }
                if self.page == 1
                    && self.sort == Sort::Latest
                    && self.direction == Direction::Desc =>
            {
                if let Discovery::Calendar { date, period } = self.discovery
                    && (!date.valid() || period == CalendarPeriod::Year)
                {
                    return Err(invalid());
                }
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }

    pub fn normalized(&self) -> Result<Self, AppError> {
        self.validate()?;
        let mut result = self.clone();
        result.tags.sort();
        result.tags.dedup();
        result.excluded_tags.sort();
        result.excluded_tags.dedup();
        Ok(result)
    }

    pub fn is_popular(&self) -> bool {
        matches!(
            self.discovery,
            Discovery::Recent { .. } | Discovery::Calendar { .. }
        )
    }

    pub fn is_period_ranking(&self) -> bool {
        matches!(self.discovery, Discovery::RankedPeriod { .. })
    }
}

// 固定站点+09:00日历，不借用用户本地时区；与旧热门日期核验共用边界。
pub(crate) fn epoch_day(date: CalendarDate) -> i64 {
    let year = i64::from(date.year) - i64::from(date.month <= 2);
    let era = year / 400;
    let yoe = year - era * 400;
    let month = i64::from(date.month) + if date.month > 2 { -3 } else { 9 };
    let doy = (153 * month + 2) / 5 + i64::from(date.day) - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

fn calendar_days(period: CalendarPeriod, date: CalendarDate) -> (i64, i64) {
    let day = epoch_day(date);
    match period {
        CalendarPeriod::Year => (
            epoch_day(CalendarDate {
                year: date.year,
                month: 1,
                day: 1,
            }),
            epoch_day(CalendarDate {
                year: date.year + 1,
                month: 1,
                day: 1,
            }),
        ),
        CalendarPeriod::Day => (day, day + 1),
        CalendarPeriod::Week => {
            let monday = day - (day + 3).rem_euclid(7);
            (monday, monday + 7)
        }
        CalendarPeriod::Month => {
            let start = epoch_day(CalendarDate { day: 1, ..date });
            let next = if date.month == 12 {
                CalendarDate {
                    year: date.year + 1,
                    month: 1,
                    day: 1,
                }
            } else {
                CalendarDate {
                    month: date.month + 1,
                    day: 1,
                    ..date
                }
            };
            (start, epoch_day(next))
        }
    }
}

pub fn calendar_bounds(period: CalendarPeriod, date: CalendarDate) -> (i64, i64) {
    let (start, end) = calendar_days(period, date);
    (start * 86400 - 9 * 3600, end * 86400 - 9 * 3600)
}

// 2026-10-31部署date:查询按UTC日期筛选，与旧popular日历的+09:00不同。
pub fn ranking_bounds(period: CalendarPeriod, date: CalendarDate) -> (i64, i64) {
    let (start, end) = calendar_days(period, date);
    (start * 86400, end * 86400)
}

pub(crate) fn civil_date(day: i64) -> String {
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn calendar_date_range(period: CalendarPeriod, date: CalendarDate) -> String {
    let (start, end) = calendar_days(period, date);
    format!("{}..{}", civil_date(start), civil_date(end - 1))
}
