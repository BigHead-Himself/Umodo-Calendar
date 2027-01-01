//! When something happens again.

use jiff::civil::{Date, DateTime, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use umodo_formats::time::Now;
use umodo_formats::words::WEEKDAYS;
use umodo_formats::words::day::{add_days, add_months, monday};
use umodo_sdk::kit::{day_of, local, micros};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unit {
    #[default]
    Day,
    Week,
    Month,
    Year,
}

/// Every so many days, weeks, months or years.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Repeat {
    pub every: u32,
    pub unit: Unit,
    /// For weeks: 0 is Monday. Without any, the day it began on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<u8>,
    /// The last day, "2027-01-31".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// So many times in all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

impl Default for Repeat {
    fn default() -> Repeat {
        Repeat { every: 1, unit: Unit::Day, days: vec![], until: None, count: None }
    }
}

const WORK: [u8; 5] = [0, 1, 2, 3, 4];

impl Repeat {
    /// "week", "weekday", or all of it.
    pub fn read(v: &Value) -> Option<Repeat> {
        let unit = |u| Some(Repeat { unit: u, ..Default::default() });
        match v.as_str() {
            Some("day") => unit(Unit::Day),
            Some("week") => unit(Unit::Week),
            Some("month") => unit(Unit::Month),
            Some("year") => unit(Unit::Year),
            Some("weekday") => Some(Repeat { unit: Unit::Week, days: WORK.to_vec(), ..Default::default() }),
            Some(_) => None,
            None if v.is_object() => serde_json::from_value(v.clone()).ok(),
            None => None,
        }
    }

    /// As short as it can be.
    pub fn write(&self) -> Value {
        for s in ["day", "weekday", "week", "month", "year"] {
            if Repeat::read(&json!(s)).as_ref() == Some(self) {
                return json!(s);
            }
        }
        json!(self)
    }

    pub fn say(&self) -> String {
        let unit = ["day", "week", "month", "year"][self.unit as usize];
        let mut s = if self.unit == Unit::Week && self.days == WORK && self.every == 1 { "On work days".to_string() } else if self.every <= 1 { format!("Every {unit}") } else { format!("Every {} {unit}s", self.every) };
        if self.unit == Unit::Week && !self.days.is_empty() && self.days != WORK {
            s += &format!(" on {}", self.days.iter().map(|d| WEEKDAYS[*d as usize % 7]).collect::<Vec<_>>().join(", "));
        }
        if let Some(u) = &self.until {
            s += &format!(" until {u}");
        }
        if let Some(n) = self.count {
            s += &format!(", {n} times");
        }
        s
    }

    /// The days it begins on, from the first one, up to `to`. Those before `from` are left out.
    pub fn days(&self, first: Date, from: Date, to: Date) -> Vec<Date> {
        let every = self.every.max(1) as i64;
        let until = self.until.as_deref().and_then(|u| u.parse::<Date>().ok()).unwrap_or(Date::MAX).min(add_days(to, -1));
        let mut out = vec![];
        let mut n = 0u32;
        let most = self.count.unwrap_or(u32::MAX);
        let mut add = |d: Date, n: &mut u32| {
            if d < first || d > until || *n >= most {
                return;
            }
            *n += 1;
            if d >= from {
                out.push(d);
            }
        };
        match self.unit {
            Unit::Week => {
                let days: Vec<u8> = if self.days.is_empty() { vec![first.weekday().to_monday_zero_offset() as u8] } else { self.days.clone() };
                let mut w = monday(first);
                // Nobody has to count what is long gone, unless its number matters.
                if self.count.is_none() && from > first {
                    let weeks = (monday(from) - w).get_days() as i64 / 7;
                    w = add_days(w, weeks.div_euclid(every) * every * 7);
                }
                while w <= until && n < most {
                    for d in &days {
                        add(add_days(w, *d as i64), &mut n);
                    }
                    w = add_days(w, 7 * every);
                }
            }
            Unit::Day => {
                let mut d = first;
                if self.count.is_none() && from > first {
                    d = add_days(first, ((from - first).get_days() as i64).div_euclid(every) * every);
                }
                while d <= until && n < most {
                    add(d, &mut n);
                    d = add_days(d, every);
                }
            }
            Unit::Month | Unit::Year => {
                let step = every * if self.unit == Unit::Year { 12 } else { 1 };
                for k in 0..4000 {
                    let d = add_months(first, k * step);
                    if d > until || n >= most {
                        break;
                    }
                    // The 31st is left out where there is none.
                    if d.day() == first.day() {
                        add(d, &mut n);
                    }
                }
            }
        }
        out
    }
}

/// A repeated beginning as moments: the same time of the day on each of its days.
pub fn starts(r: Option<&Repeat>, first: i64, from: i64, to: i64, now: &Now) -> Vec<i64> {
    let Some(r) = r else { return if first < to { vec![first] } else { vec![] } };
    let d0: DateTime = local(first, now);
    r.days(d0.date(), day_of(from, now), add_days(day_of(to, now), 1)).into_iter().map(|d| micros(d.to_datetime(d0.time()), now)).filter(|t| *t < to).collect()
}

pub fn weekday(d: Date) -> usize {
    match d.weekday() {
        Weekday::Monday => 0,
        w => w.to_monday_zero_offset() as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn days() {
        let r = |v: Value| Repeat::read(&v).unwrap();
        let d = |m: i8, d: i8| date(2026, m, d);
        assert_eq!(r(json!("week")).days(d(11, 4), d(11, 10), d(11, 26)), vec![d(11, 11), d(11, 18), d(11, 25)]);
        assert_eq!(r(json!("weekday")).days(d(11, 5), d(11, 6), d(11, 11)), vec![d(11, 6), d(11, 9), d(11, 10)]);
        assert_eq!(r(json!("month")).days(d(1, 31), d(2, 1), d(6, 1)), vec![d(3, 31), d(5, 31)]);
        assert_eq!(r(json!({"every": 2, "unit": "week", "days": [0, 2], "count": 3})).days(d(11, 4), d(11, 1), d(12, 30)), vec![d(11, 4), d(11, 16), d(11, 18)]);
        assert_eq!(r(json!({"unit": "day", "until": "2026-11-06"})).days(d(11, 4), d(11, 5), d(12, 1)), vec![d(11, 5), d(11, 6)]);
        assert_eq!(r(json!("weekday")).write(), json!("weekday"));
        assert_eq!(r(json!({"every": 2, "unit": "week", "days": [0, 2]})).say(), "Every 2 weeks on Mon, Wed");
    }
}
