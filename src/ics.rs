//! iCalendar files (RFC 5545), as other calendars write them: read into events, and written.

use crate::repeat::{Repeat, Unit};
use jiff::civil::{Date, DateTime};
use serde_json::{Map, Value, json};
use umodo_formats::time::{Now, utc_text};
use umodo_formats::words::day::add_days;
use umodo_sdk::kit::micros;

/// "DTSTART;TZID=Europe/Berlin" with "20261118T093000".
fn when(name: &str, v: &str, now: &Now) -> Option<Result<i64, Date>> {
    let date: Date = format!("{}-{}-{}", v.get(..4)?, v.get(4..6)?, v.get(6..8)?).parse().ok()?;
    if v.len() < 15 {
        return Some(Err(date));
    }
    let t: jiff::civil::Time = format!("{}:{}:{}", v.get(9..11)?, v.get(11..13)?, v.get(13..15)?).parse().ok()?;
    let d: DateTime = date.to_datetime(t);
    if v.ends_with('Z') {
        return Some(Ok(jiff::tz::TimeZone::UTC.to_ambiguous_timestamp(d).compatible().ok()?.as_microsecond()));
    }
    let zone = name.split(';').find_map(|p| p.strip_prefix("TZID=")).and_then(|z| jiff::tz::TimeZone::get(z.trim_matches('"')).ok());
    Some(Ok(match zone { Some(z) => z.to_ambiguous_timestamp(d).compatible().ok()?.as_microsecond(), None => micros(d, now) }))
}

fn plain(v: &str) -> String {
    v.replace("\\n", "\n").replace("\\N", "\n").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")
}

const DAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

fn rule(v: &str) -> Option<Repeat> {
    let get = |k: &str| v.split(';').find_map(|p| p.strip_prefix(k)?.strip_prefix('='));
    let unit = match get("FREQ")? { "DAILY" => Unit::Day, "WEEKLY" => Unit::Week, "MONTHLY" => Unit::Month, "YEARLY" => Unit::Year, _ => return None };
    Some(Repeat {
        every: get("INTERVAL").and_then(|n| n.parse().ok()).unwrap_or(1),
        unit,
        days: if unit == Unit::Week { get("BYDAY").map(|l| l.split(',').filter_map(|d| DAYS.iter().position(|x| *x == d).map(|n| n as u8)).collect()).unwrap_or_default() } else { vec![] },
        until: get("UNTIL").and_then(|u| Some(format!("{}-{}-{}", u.get(..4)?, u.get(4..6)?, u.get(6..8)?))),
        count: get("COUNT").and_then(|n| n.parse().ok()),
    })
}

/// The name of the calendar, if it has one, and its events.
pub fn read(text: &str, now: &Now) -> (Option<String>, Vec<Map<String, Value>>) {
    // A line that begins with a blank goes on from the one before.
    let text = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut name = None;
    let mut out = vec![];
    let mut e: Option<Map<String, Value>> = None;
    let (mut from, mut to) = (None, None);
    let mut inner = 0;
    for l in text.lines() {
        let Some((k, v)) = l.split_once(':') else { continue };
        let key = k.split(';').next().unwrap_or("").to_uppercase();
        match (key.as_str(), v) {
            ("BEGIN", "VEVENT") => { e = Some(Map::new()); (from, to, inner) = (None, None, 0); }
            ("END", "VEVENT") => {
                let Some(mut m) = e.take() else { continue };
                match (from, to) {
                    // The end of whole days is the day after in these files.
                    (Some(Err(a)), b) => {
                        let b = match b { Some(Err(b)) => add_days(b, -1).max(a), _ => a };
                        m.extend([("start".to_string(), json!(a.to_string())), ("end".into(), json!(b.to_string())), ("all-day".into(), json!(true))]);
                    }
                    (Some(Ok(a)), b) => {
                        let b = match b { Some(Ok(b)) => b, _ => a + 1_800_000_000 };
                        m.extend([("start".to_string(), json!(utc_text(a))), ("end".into(), json!(utc_text(b)))]);
                    }
                    _ => continue,
                }
                m.entry("title").or_insert(json!("Event"));
                out.push(m);
            }
            ("BEGIN", _) if e.is_some() => inner += 1,
            ("END", _) if e.is_some() => inner -= 1,
            ("X-WR-CALNAME", v) if e.is_none() => name = Some(plain(v)),
            ("TRIGGER", v) if inner > 0 => {
                // "-PT15M", "-P1D"
                if let (Some(m), Some(r)) = (&mut e, v.strip_prefix('-').and_then(|v| v.strip_prefix('P'))) {
                    let r = r.trim_start_matches('T');
                    let n: i64 = r.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
                    let mins = n * match r.chars().find(|c| c.is_alphabetic()) { Some('H') => 60, Some('D') => 1440, Some('W') => 10080, _ => 1 };
                    if let Some(l) = m.entry("reminders").or_insert(json!([])).as_array_mut() {
                        l.push(json!(mins));
                    }
                }
            }
            (key, v) if inner == 0 => {
                let Some(m) = &mut e else { continue };
                match key {
                    "SUMMARY" => { m.insert("title".into(), json!(plain(v))); }
                    "LOCATION" if !v.is_empty() => { m.insert("place".into(), json!(plain(v))); }
                    "DESCRIPTION" if !v.is_empty() => { m.insert("notes".into(), json!(plain(v))); }
                    "DTSTART" => from = when(k, v, now),
                    "DTEND" => to = when(k, v, now),
                    "RRULE" => if let Some(r) = rule(v) { m.insert("repeats".into(), r.write()); },
                    "STATUS" if v == "TENTATIVE" => { m.insert("shows".into(), json!("tentative")); }
                    "TRANSP" if v == "TRANSPARENT" => { m.insert("shows".into(), json!("free")); }
                    "CATEGORIES" => { m.insert("tag".into(), json!(v.split(',').map(plain).collect::<Vec<_>>())); }
                    "ATTENDEE" => {
                        let who = k.split(';').find_map(|p| p.strip_prefix("CN=")).map(|s| s.trim_matches('"')).unwrap_or(v.trim_start_matches("mailto:"));
                        if let Some(l) = m.entry("people").or_insert(json!([])).as_array_mut() {
                            l.push(json!(who));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    (name, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file() {
        let now = Now::fixed("2026-11-18T14:30:00Z");
        let t = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Rowing club\r\nBEGIN:VEVENT\r\nSUMMARY:Training\\, long\r\n  lap\r\nDTSTART;TZID=Europe/Berlin:20261118T183000\r\nDTEND;TZID=Europe/Berlin:20261118T200000\r\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=WE,FR;COUNT=6\r\nATTENDEE;CN=\"Mara Lind\":mailto:m@example.org\r\nBEGIN:VALARM\r\nTRIGGER:-PT15M\r\nDESCRIPTION:no\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Regatta\r\nDTSTART;VALUE=DATE:20261205\r\nDTEND;VALUE=DATE:20261207\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let (n, l) = read(t, &now);
        assert_eq!(n.as_deref(), Some("Rowing club"));
        assert_eq!(Value::Object(l[0].clone()), json!({"title": "Training, long lap", "repeats": {"every": 2, "unit": "week", "days": [2, 4], "count": 6}, "people": ["Mara Lind"], "reminders": [15], "start": "2026-11-18T17:30:00Z", "end": "2026-11-18T19:00:00Z"}));
        assert_eq!((l[1]["start"].as_str(), l[1]["end"].as_str(), l[1]["all-day"].as_bool()), (Some("2026-12-05"), Some("2026-12-06"), Some(true)));
    }
}
