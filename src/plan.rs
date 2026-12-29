//! What has a time: events, and what other apps have planned.

use crate::repeat::{Repeat, starts};
use jiff::civil::Date;
use metalcore::widgets::time::add_days;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::rc::Rc;
use trakore::MINUTE;
use umodo_formats::time::utc_text;
use umodo_kit::{Items, Past, Thing, day_of, day_start};
use umodo_sdk::Cx;

/// Whose it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Of {
    #[default]
    Event,
    Task,
    Training,
    Meal,
}

impl Of {
    /// The other apps, as they are called under Calendars.
    pub const OTHERS: [(Of, &'static str, &'static str); 3] = [(Of::Task, "Tasks", "check"), (Of::Training, "Training", "dumbbell"), (Of::Meal, "Meals", "utensils")];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shows {
    #[default]
    Busy,
    Free,
    Tentative,
}

impl Shows {
    pub const ALL: [(&'static str, &'static str, &'static str); 3] = [("circle-dot", "Busy", "Others see that you are busy"), ("circle", "Free", "It is only there to be known"), ("circle-dashed", "Tentative", "It isn't sure yet")];
    pub fn name(self) -> &'static str {
        ["busy", "free", "tentative"][self as usize]
    }
    pub fn read(s: &str) -> Shows {
        match s { "free" => Shows::Free, "tentative" => Shows::Tentative, _ => Shows::Busy }
    }
}

/// One time that something happens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Occ {
    pub id: String,
    pub of: Of,
    pub title: String,
    pub icon: String,
    pub start: i64,
    pub end: i64,
    /// It takes whole days: the first and the last one.
    pub days: Option<(Date, Date)>,
    pub repeats: bool,
    pub hue: f32,
    pub calendar: String,
    pub place: String,
    pub shows: Shows,
    /// The pieces that it is made of, if there is something else in between.
    pub blocks: Vec<(i64, i64)>,
    pub people: Vec<String>,
}

impl Occ {
    /// "0193f2a0-…@1794999600000000"
    pub fn key(&self) -> String {
        format!("{}@{}", self.id, self.start)
    }
    pub fn long(&self) -> i64 {
        self.end - self.start
    }
    pub fn pieces(&self) -> Vec<(i64, i64)> {
        if self.blocks.is_empty() { vec![(self.start, self.end)] } else { self.blocks.clone() }
    }
}

pub fn read_key(k: &str) -> Option<(&str, i64)> {
    let (id, at) = k.rsplit_once('@')?;
    Some((id, at.parse().ok()?))
}

/// What a change of a repeated event is meant for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    One,
    Later,
    All,
}

/// What is to be changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Time(i64, i64),
    Days(Date, Date),
    Infos(Map<String, Value>),
    Blocks(Vec<(i64, i64)>),
    Gone,
}

type Kept = HashMap<(i64, i64), (u64, Rc<Vec<Occ>>)>;

pub struct Plan {
    pub items: Items,
    pub past: Past,
    /// What isn't shown: ids of calendars, and names of other apps.
    pub hidden: Vec<String>,
    kept: Kept,
    hid: u64,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan { items: Items::new(&["event", "calendar", "task", "project", "routine", "regime", "place"]), past: Past::default(), hidden: vec![], kept: HashMap::new(), hid: 0 }
    }
}

/// A day of an event that takes whole days.
fn date(t: &Thing, k: &str) -> Option<Date> {
    t.text(k).get(..10)?.parse().ok()
}

impl Plan {
    pub fn mark(&self) -> u64 {
        self.items.mark ^ self.past.mark << 24 ^ self.hid << 48
    }

    pub fn hide(&mut self, what: &str, yes: bool) {
        self.hidden.retain(|h| h != what);
        if yes {
            self.hidden.push(what.into());
        }
        self.hid += 1;
    }

    pub fn calendars(&self) -> Vec<&Thing> {
        let mut l: Vec<&Thing> = self.items.of("calendar").collect();
        l.sort_by_key(|c| c.title().to_lowercase());
        l
    }

    pub fn hue(&self, calendar: &str) -> f32 {
        self.items.get(calendar).and_then(|c| c.number("hue")).unwrap_or(205.0) as f32
    }

    fn occ(&self, t: &Thing, of: Of, start: i64, end: i64) -> Occ {
        let calendar = t.text("calendar").to_string();
        let project = t.text("project");
        let hue = match of {
            Of::Event => self.hue(&calendar),
            Of::Task => self.items.named("project", project).and_then(|p| p.number("hue")).unwrap_or(50.0) as f32,
            Of::Training => 5.0,
            Of::Meal => 95.0,
        };
        let icon = match of {
            Of::Event => t.text("icon").to_string(),
            Of::Task => self.items.named("project", project).map(|p| p.text("icon").to_string()).unwrap_or("check".into()),
            Of::Training => "dumbbell".into(),
            Of::Meal => "utensils".into(),
        };
        let shift = start - t.time("start").unwrap_or(start);
        // Pieces count from the beginning, so that they move with it.
        let blocks = t.whole("blocks")["pieces"].as_array().map(|a| a.iter().filter_map(|b| Some((start + b[0].as_i64()? * MINUTE, start + (b[0].as_i64()? + b[1].as_i64()?) * MINUTE))).collect()).unwrap_or_default();
        let _ = shift;
        Occ { id: t.id.clone(), of, title: t.title().into(), icon, start, end, days: None, repeats: Repeat::read(t.whole("repeats")).is_some(), hue, calendar, place: t.text("place").into(), shows: Shows::read(t.text("shows")), blocks, people: t.list("people") }
    }

    fn times(&self, cx: &Cx, t: &Thing, of: Of, from: i64, to: i64, out: &mut Vec<Occ>) {
        let now = cx.now();
        let r = Repeat::read(t.whole("repeats"));
        let without = t.list("except");
        if t.flag("all-day") {
            let (Some(a), Some(b)) = (date(t, "start"), date(t, "end").or(date(t, "start"))) else { return };
            let long = metalcore::widgets::time::days_between(a, b).max(0);
            let (fd, td) = (day_of(from, &now), day_of(to - 1, &now));
            let l = match &r {
                Some(r) => r.days(a, add_days(fd, -long), add_days(td, 1)),
                None => vec![a],
            };
            for d in l.into_iter().filter(|d| *d <= td && add_days(*d, long) >= fd && !without.contains(&d.to_string())) {
                let last = add_days(d, long);
                out.push(Occ { days: Some((d, last)), ..self.occ(t, of, day_start(d, &now), day_start(add_days(last, 1), &now)) });
            }
            return;
        }
        let Some(a) = t.time("start") else { return };
        let long = t.time("end").map_or(30 * MINUTE, |e| (e - a).max(0));
        for s in starts(r.as_ref(), a, from - long, to, &now) {
            if s + long > from && s < to && !without.contains(&day_of(s, &now).to_string()) {
                out.push(self.occ(t, of, s, s + long));
            }
        }
    }

    /// Everything that touches a stretch of time, the first one first, whether it is hidden or not.
    pub fn all(&mut self, cx: &Cx, from: i64, to: i64) -> Rc<Vec<Occ>> {
        let mark = self.mark();
        if let Some((m, l)) = self.kept.get(&(from, to))
            && *m == mark
        {
            return l.clone();
        }
        let mut l = vec![];
        for t in self.items.all() {
            match t.kind.as_str() {
                "event" => self.times(cx, t, Of::Event, from, to, &mut l),
                "task" if !t.text("start").is_empty() => self.times(cx, t, Of::Task, from, to, &mut l),
                "routine" if !t.text("start").is_empty() => self.times(cx, t, Of::Training, from, to, &mut l),
                _ => {}
            }
        }
        for (track, recs) in self.past.read(cx, "food.meal", from, to).iter() {
            for r in recs {
                let what: Vec<&str> = r.v["rows"].as_array().into_iter().flatten().filter_map(|x| x["title"].as_str()).collect();
                l.push(Occ { id: format!("{track}#{}", r.t), of: Of::Meal, title: r.v["name"].as_str().unwrap_or("Meal").into(), icon: "utensils".into(), start: r.t, end: r.t + r.d.max(20 * MINUTE), hue: 95.0, place: what.join(", "), shows: Shows::Free, ..Default::default() });
            }
        }
        l.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)).then(a.title.cmp(&b.title)));
        let l = Rc::new(l);
        if self.kept.len() > 60 {
            self.kept.clear();
        }
        self.kept.insert((from, to), (mark, l.clone()));
        l
    }

    pub fn is_hidden(&self, o: &Occ) -> bool {
        let name = match o.of { Of::Event => &o.calendar, Of::Task => "Tasks", Of::Training => "Training", Of::Meal => "Meals" };
        self.hidden.iter().any(|h| h == name)
    }

    /// What is shown of it.
    pub fn between(&mut self, cx: &Cx, from: i64, to: i64) -> Vec<Occ> {
        let l = self.all(cx, from, to);
        l.iter().filter(|o| !self.is_hidden(o)).cloned().collect()
    }

    pub fn find(&mut self, cx: &Cx, key: &str) -> Option<Occ> {
        let (id, at) = read_key(key)?;
        let l = self.all(cx, at - 60 * MINUTE, at + 60 * MINUTE);
        l.iter().find(|o| o.id == id && o.start == at).cloned()
    }

    /// The calendar for new events: the one used last.
    pub fn usual_calendar(&self) -> String {
        let last = self.items.of("event").max_by_key(|e| e.id.clone()).map(|e| e.text("calendar").to_string());
        let l = self.calendars();
        let own = |c: &&&Thing| c.text("from").is_empty();
        last.filter(|c| l.iter().any(|x| x.id == *c && x.text("from").is_empty())).or(l.iter().find(own).map(|c| c.id.clone())).unwrap_or_default()
    }

    pub fn make(&mut self, cx: &mut Cx, title: &str, start: i64, end: i64) -> Option<String> {
        let mut calendar = self.usual_calendar();
        if calendar.is_empty() {
            calendar = self.items.make(cx, "calendar", obj(json!({"title": "Calendar", "hue": 205.0})), "")?;
        }
        let id = self.items.make(cx, "event", obj(json!({"title": title, "calendar": calendar, "start": utc_text(start), "end": utc_text(end)})), "The event is gone")?;
        Some(format!("{id}@{start}"))
    }

    /// Changes one of them. The answer: its key from now on.
    pub fn change(&mut self, cx: &mut Cx, o: &Occ, c: &Change, w: Which) -> Option<String> {
        let now = cx.now();
        if o.of == Of::Meal {
            // Meals are records of Mofoods'.
            let (track, at) = o.id.rsplit_once('#')?;
            let at: i64 = at.parse().ok()?;
            let r = self.past.read(cx, track, at, at + 1).get(track)?.iter().find(|r| r.t == at)?.clone();
            match c {
                Change::Time(a, _) => { self.past.put(cx, track, at, &trakore::Rec { t: *a, ..r })?; }
                Change::Gone => self.past.drop(cx, track, at),
                _ => return None,
            }
            return None;
        }
        let t = self.items.get(&o.id)?.clone();
        if *c == Change::Gone && (w == Which::All || !o.repeats) {
            if o.of == Of::Event {
                self.items.remove(cx, std::slice::from_ref(&o.id), &format!("\"{}\"", o.title));
            } else {
                // A task without a time is a task still.
                self.items.put(cx, &o.id, obj(json!({"start": null, "end": null})), "It has its time again");
            }
            return None;
        }
        let day = day_of(o.start, &now);
        // What stands in the item for the new time; `was` and `is`: how the beginning has moved.
        let timed = |c: &Change, t: &Thing, whole: bool| -> (Map<String, Value>, i64) {
            match c {
                Change::Time(a, b) => {
                    let first = t.time("start").unwrap_or(o.start);
                    let start = if whole { first + (a - o.start) } else { *a };
                    let mut m = obj(json!({"start": utc_text(start), "end": utc_text(start + b - a), "all-day": null}));
                    // A repeated event on certain days goes to other ones.
                    if whole
                        && let Some(mut r) = Repeat::read(t.whole("repeats")).filter(|r| !r.days.is_empty() && r.write() != json!("weekday"))
                    {
                        let by = metalcore::widgets::time::days_between(day, day_of(*a, &now));
                        r.days = r.days.iter().map(|d| (*d as i64 + by).rem_euclid(7) as u8).collect();
                        r.days.sort();
                        m.insert("repeats".into(), r.write());
                    }
                    (m, *a)
                }
                Change::Days(a, b) => {
                    let by = if whole { date(t, "start").map_or(0, |f| metalcore::widgets::time::days_between(day, f)) } else { 0 };
                    (obj(json!({"start": add_days(*a, by).to_string(), "end": add_days(*b, by).to_string(), "all-day": true, "blocks": null})), day_start(*a, &now))
                }
                Change::Infos(m) => (m.clone(), o.start),
                Change::Blocks(l) => {
                    let a = l.iter().map(|b| b.0).min().unwrap_or(o.start);
                    let b = l.iter().map(|b| b.1).max().unwrap_or(o.end);
                    let first = t.time("start").unwrap_or(o.start);
                    let start = if whole { first + a - o.start } else { a };
                    let v = if l.len() > 1 { json!({"pieces": l.iter().map(|x| [(x.0 - a) / MINUTE, (x.1 - x.0) / MINUTE]).collect::<Vec<_>>()}) } else { Value::Null };
                    (obj(json!({"start": utc_text(start), "end": utc_text(start + b - a), "blocks": v})), a)
                }
                Change::Gone => (Map::new(), o.start),
            }
        };
        if !o.repeats || w == Which::All {
            let (m, at) = timed(c, &t, o.repeats);
            self.items.put(cx, &o.id, m, "It is as before");
            return Some(format!("{}@{at}", o.id));
        }
        // The rest of the series stays as it is; this one, or all from here on, are a new one.
        let mut new = t.infos.clone();
        new.shift_remove("except");
        if o.days.is_some() {
            let (a, b) = o.days?;
            new.extend(obj(json!({"start": a.to_string(), "end": b.to_string()})));
        } else {
            new.extend(obj(json!({"start": utc_text(o.start), "end": utc_text(o.end)})));
        }
        let old = match w {
            Which::One => {
                new.shift_remove("repeats");
                let mut l = t.list("except");
                l.push(day.to_string());
                obj(json!({"except": l}))
            }
            _ => {
                let mut r = Repeat::read(t.whole("repeats"))?;
                if let Some(n) = r.count {
                    // The new series has what is left.
                    let first = day_of(t.time("start").or(date(&t, "start").map(|d| day_start(d, &now)))?, &now);
                    let before = r.days(first, first, day).len() as u32;
                    new.insert("repeats".into(), Repeat { count: Some(n.saturating_sub(before).max(1)), ..r.clone() }.write());
                    r.count = None;
                }
                r.until = Some(add_days(day, -1).to_string());
                obj(json!({"repeats": r.write()}))
            }
        };
        self.items.put(cx, &o.id, old, "It is as before");
        if *c == Change::Gone {
            return None;
        }
        let (m, at) = timed(c, &t, false);
        for (k, v) in m {
            if v.is_null() { new.shift_remove(&k); } else { new.insert(k, v); }
        }
        let id = self.items.make(cx, &t.kind, new, "The new one is gone")?;
        Some(format!("{id}@{at}"))
    }
}

pub fn obj(v: Value) -> Map<String, Value> {
    match v { Value::Object(m) => m, _ => Map::new() }
}
