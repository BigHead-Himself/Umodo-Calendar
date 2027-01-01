//! Days beside each other, with their hours from top to bottom.

use crate::plan::{Change, Occ, Of, Shows};
use crate::{Calendar, Draft, Near};
use jiff::civil::Date;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use umodo_formats::types::record::{DAY, HOUR, MINUTE};
use umodo_formats::words::day::{MONTHS, add_days, days_between, monday, say};
use umodo_formats::words::{WEEKDAYS, duration};
use umodo_sdk::color::theme;
use umodo_sdk::explore::hue_of;
use umodo_sdk::kit::{Period, Scale, day_of, day_start, real, wall};
use umodo_sdk::parts::kit::{Lane, LaneDid, LaneOver, Lanes, Span, Top};
use umodo_sdk::parts::pop;
use umodo_sdk::ui::Ui;
use umodo_sdk::{Area, Cx};

/// Times are changed in steps of this.
const STEP: i64 = 15 * MINUTE;

pub fn hash(x: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish().max(2)
}

impl Calendar {
    /// Which days are side by side, as many as there is room for beside the hours.
    pub fn days_shown(&self, area: Area, wide: f32) -> Vec<Date> {
        let Some(p) = self.ex.period(area) else { return vec![] };
        let fit = (((wide - 54.0) / 92.0).floor() as i64).clamp(1, 14);
        if let Some((a, b)) = self.sights.get(&area).and_then(|s| s.range) {
            return (0..=days_between(a, b).min(fit - 1)).map(|n| add_days(a, n)).collect();
        }
        if p.scale == Scale::Day {
            return vec![p.day];
        }
        if fit >= 7 { (0..7).map(|n| add_days(monday(p.day), n)).collect() } else { (0..fit).map(|n| add_days(p.day, n)).collect() }
    }

    /// The new event of an area, as it would be.
    pub fn drafts(&self, area: Area) -> Option<Occ> {
        self.draft.as_ref().filter(|d| d.area == area).map(|d| d.occ(self.plan.hue(&d.form.calendar)))
    }

    /// It isn't sure, or it isn't what somebody looks for.
    pub fn is_faint(o: &Occ, find: &str) -> bool {
        o.shows == Shows::Tentative || !find.is_empty() && !o.title.to_lowercase().contains(find)
    }

    pub fn days_main(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) -> Option<Near> {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let t = theme();
        let days = self.days_shown(area, ui.available_width());
        let first = *days.first()?;
        let l = self.plan.between(cx, day_start(first, &now), day_start(add_days(first, days.len() as i64), &now));
        let find = self.find(area);
        let s = self.sights.get(&area)?;
        let (mut view, chosen) = (s.view, s.chosen.clone());

        let name = |n: usize, d: Date| match d {
            _ if days.len() == 1 => say(d, today),
            _ if n == 0 || d.day() == 1 => format!("{} {} {}", WEEKDAYS[crate::repeat::weekday(d)], d.day(), &MONTHS[d.month() as usize - 1][..3]),
            _ => format!("{} {}", WEEKDAYS[crate::repeat::weekday(d)], d.day()),
        };
        let mut lanes: Vec<Lane> = days.iter().enumerate().map(|(n, d)| Lane { title: name(n, *d), start: wall(day_start(*d, &now), &now), lit: *d == today && days.len() > 1, color: (*d == today).then_some(t.c.accent), ..Default::default() }).collect();
        let mut tops = vec![];
        // What is drawn: an event, and which of its pieces.
        let mut found: HashMap<u64, (Occ, usize)> = HashMap::new();
        let mut ids: HashMap<String, u64> = HashMap::new();
        let draft = self.drafts(area);
        for o in l.iter().chain(&draft) {
            let key = o.key();
            let text = if o.title.is_empty() { "New event".into() } else { o.title.clone() };
            if let Some((a, b)) = o.days {
                let id = hash((&key, "days"));
                tops.push(Top { id, from: days_between(first, a), to: days_between(first, b), text, icon: o.icon.clone(), color: t.hue(o.hue), about: o.place.clone(), faint: Self::is_faint(o, &find), fixed: false });
                found.insert(id, (o.clone(), 0));
                ids.insert(key, id);
                continue;
            }
            for (k, (a, b)) in o.pieces().iter().enumerate() {
                // What goes past midnight is in both days.
                for (n, d) in days.iter().enumerate() {
                    let (x, y) = (day_start(*d, &now), day_start(add_days(*d, 1), &now));
                    if *b <= x || *a >= y && !(a == b && *a == x) {
                        continue;
                    }
                    let id = hash((&key, k, n));
                    ids.entry(key.clone()).or_insert(id);
                    found.insert(id, (o.clone(), k));
                    let who = if o.people.is_empty() { String::new() } else { format!("\nWith {}", o.people.join(", ")) };
                    let to = if *b >= y { lanes[n].start + DAY as f64 } else { wall(*b, &now) };
                    lanes[n].spans.push(Span {
                        id,
                        from: wall((*a).max(x), &now),
                        to,
                        text: text.clone(),
                        icon: o.icon.clone(),
                        color: t.hue(o.hue),
                        about: format!("{}{}{who}{}", duration((b - a) as f64), if o.place.is_empty() { String::new() } else { format!("\n{}", o.place) }, if o.repeats { "\nRepeats" } else { "" }),
                        faint: Self::is_faint(o, &find),
                        more: if o.of == Of::Event { o.place.clone() } else { String::new() },
                        fixed: false,
                    });
                }
            }
        }
        if self.recorded {
            self.recorded(cx, &days, &mut lanes, view);
        }

        let long = self.long_day(cx);
        let lit = chosen.as_ref().and_then(|c| ids.get(c)).copied();
        let tip = if days.len() == 1 { "Show the week" } else { "Show only this day" };
        let done = Lanes::new("days", &lanes, &mut view, (0.0, DAY as f64)).now(wall(now.at, &now)).down(true).hours().within().share().edit(STEP as f64).chosen(lit).tops(tops).name_tip(tip).takes(&["task"], long as f64).show(ui);
        if let Some(s) = self.sights.get_mut(&area) {
            s.view = view;
        }
        self.over = match done.over {
            LaneOver::Span(..) | LaneOver::Moment(..) | LaneOver::Top(_) => "event",
            LaneOver::End(..) => "end",
            LaneOver::Lane(_) => "free-time",
            LaneOver::Above(_) => "all-day",
            LaneOver::Head(_) => "day",
            _ => "",
        };

        // Tasks that are carried here get a time.
        if let Some((_, at, load)) = &done.dropped {
            self.plan_task(cx, &load.items, real(*at, &now), long);
        }
        // A new event isn't there yet, so there is nothing to be chosen.
        let there = |id: &u64| found.get(id).filter(|f| !f.0.id.is_empty());
        let mut moved = None;
        match done.did {
            Some(LaneDid::Clicked { id, .. } | LaneDid::Menu { id, .. }) => if let Some((o, _)) = there(&id) { self.pick(area, o, false) },
            Some(LaneDid::Double { id, .. }) => if let Some((o, _)) = there(&id) { self.pick(area, o, true) },
            Some(LaneDid::Top { id, by }) => {
                if let Some((o, _)) = found.get(&id) && let Some((a, b)) = o.days {
                    let to = (add_days(a, by), add_days(b, by));
                    if !o.id.is_empty() {
                        moved = Some((o.clone(), Change::Days(to.0, to.1)));
                    } else if let Some(d) = &mut self.draft {
                        d.form.days = Some(to);
                    }
                }
            }
            Some(LaneDid::New { from, to, .. }) => {
                let (a, b) = (real(from, &now), real(to, &now));
                let brushed = chosen.filter(|_| done.held.shift || done.held.alt).and_then(|c| self.plan.find(cx, &c));
                match brushed {
                    Some(o) => {
                        let l = if done.held.shift { add(o.pieces(), (a, b)) } else { take(o.pieces(), (a, b)) };
                        moved = Some((o, if l.is_empty() { Change::Gone } else { Change::Blocks(l) }));
                    }
                    None => self.draft = Some(Draft::new(area, a, b, &self.plan)),
                }
            }
            // A click beside something that is open only closes it.
            Some(LaneDid::Above { .. }) => (self.draft, self.short) = (None, None),
            Some(LaneDid::Empty { at, .. }) => {
                if self.draft.take().is_none() && self.short.take().is_none() {
                    let a = real((at / STEP as f64).floor() * STEP as f64, &now);
                    self.draft = Some(Draft::new(area, a, a + long, &self.plan));
                }
            }
            Some(LaneDid::AboveDouble { lane }) => self.draft = days.get(lane).map(|d| Draft::whole(area, *d, *d, &self.plan, &now)),
            Some(LaneDid::Head(n)) => if let Some(d) = days.get(n) {
                let one = days.len() == 1 && self.ex.period(area).is_some_and(|p| p.scale == Scale::Day);
                self.show(area, if one { "Week" } else { "Day" }, Some(*d));
            },
            Some(LaneDid::Changed { id, from, to, was, .. }) => if let Some((o, k)) = found.get(&id) {
                let mut l = o.pieces();
                let (a, b) = l[*k];
                // One that goes past midnight is moved as a whole.
                let old = (wall(a, &now), wall(b, &now));
                let cut = (days.get(was).is_some_and(|d| a < day_start(*d, &now)), days.get(was).is_some_and(|d| b > day_start(add_days(*d, 1), &now)));
                let shown = lanes.get(was).and_then(|x| x.spans.iter().find(|s| s.id == id)).map_or(old, |s| (s.from, s.to));
                let new = if (to - from - (shown.1 - shown.0)).abs() < 1.0 { (old.0 + from - shown.0, old.1 + from - shown.0) } else { (if cut.0 { old.0 } else { from }, if cut.1 { old.1 } else { to }) };
                let new = (real(new.0, &now), real(new.1, &now));
                if o.id.is_empty() {
                    if let Some(d) = &mut self.draft {
                        (d.form.start, d.form.end) = new;
                    }
                } else {
                    l[*k] = new;
                    moved = Some((o.clone(), if l.len() > 1 { Change::Blocks(join(l)) } else { Change::Time(l[0].0, l[0].1) }));
                }
            },
            _ => (),
        }
        if let Some((o, c)) = moved {
            self.change(cx, area, &o, c);
        }
        // The menu of what is under the mouse.
        if done.response.secondary_clicked() {
            self.menu = match done.over { LaneOver::Span(_, id) | LaneOver::End(_, id) | LaneOver::Moment(_, id) | LaneOver::Top(id) => there(&id).map(|f| f.0.clone()), _ => None };
        }
        if let Some(o) = self.menu.clone() {
            pop::context_menu(&done.response, |ui| self.occ_menu(ui, cx, area, &o));
        }
        Some(Near { shown: done.response, ids })
    }

    /// Selects an event, or opens it beside what shows it.
    pub fn pick(&mut self, area: Area, o: &Occ, open: bool) {
        self.draft = None;
        self.choose(area, &o.key());
        self.short = open.then(|| o.key());
    }

    /// Gives tasks a time, one after the other.
    pub fn plan_task(&mut self, cx: &mut Cx, ids: &[String], at: i64, long: i64) {
        for (n, id) in ids.iter().enumerate() {
            let a = at + n as i64 * long;
            self.plan.items.put(cx, id, crate::plan::obj(serde_json::json!({"start": umodo_formats::time::utc_text(a), "end": umodo_formats::time::utc_text(a + long)})), "It has no time again");
        }
    }

    /// Along the edge of each day: what was in front at that time.
    fn recorded(&mut self, cx: &Cx, days: &[Date], lanes: &mut [Lane], view: (f64, f64)) {
        let now = cx.now();
        let own = self.plan.past.device(cx);
        // What would be less than a point high isn't seen.
        let least = (view.1 - view.0) / 1000.0;
        for (lane, d) in lanes.iter_mut().zip(days) {
            let (a, b) = (day_start(*d, &now), day_start(add_days(*d, 1), &now));
            if a > now.at {
                continue;
            }
            let hand = self.plan.past.read(cx, "tracker.project", a, b);
            let front = self.plan.past.read(cx, &format!("{own}/core/app.focus"), a, b);
            for r in front.values().flatten().filter(|r| r.d as f64 >= least) {
                let (from, to) = (wall(r.t, &now), wall(r.end().min(b - 1), &now));
                let app = r.v["app"].as_str().or(r.v.as_str()).unwrap_or("");
                if app.is_empty() || to - lane.start < view.0 || from - lane.start > view.1 {
                    continue;
                }
                let of = hand.values().flatten().find(|h| h.t <= r.t && h.end() > r.t).and_then(|h| h.v["project"].as_str().map(String::from));
                let hue = of.as_deref().and_then(|p| self.plan.items.named("project", p)).and_then(|p| p.number("hue")).map_or(hue_of(app), |h| h as f32);
                let about = [of.as_deref(), r.v["title"].as_str()].into_iter().flatten().collect::<Vec<_>>().join("\n");
                lane.side.push(Span { id: 0, from, to, text: app.into(), color: theme().hue(hue), about, ..Default::default() });
            }
        }
    }

    /// How long a new event is.
    pub fn long_day(&self, cx: &Cx) -> i64 {
        cx.call("setting", serde_json::json!({"name": "length"})).ok().and_then(|v| v.as_f64()).map_or(30, |m| m as i64).max(5) * MINUTE
    }

    /// The next full hour of a day, or one in the morning if that is another day than today.
    pub fn free_hour(&self, d: Date, cx: &Cx) -> i64 {
        let now = cx.now();
        if d == day_of(now.at, &now) { now.at - now.at.rem_euclid(HOUR) + HOUR } else { day_start(d, &now) + 9 * HOUR }
    }

    pub fn show(&mut self, area: Area, seek: &str, day: Option<Date>) {
        self.ex.ex.show(area, seek);
        if let Some(s) = self.sights.get_mut(&area) {
            s.range = None;
        }
        let Some(p) = self.ex.period(area) else { return };
        let scale = crate::SEEKS.iter().find(|s| s.0 == seek).map_or(p.scale, |s| s.1);
        self.ex.set_period(area, Period::new(scale, day.unwrap_or(p.day)));
    }
}

/// The pieces with one more, and those that touch as one.
pub fn add(mut l: Vec<(i64, i64)>, x: (i64, i64)) -> Vec<(i64, i64)> {
    l.push(x);
    join(l)
}

pub fn join(mut l: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    l.sort();
    let mut out: Vec<(i64, i64)> = vec![];
    for (a, b) in l {
        match out.last_mut() {
            Some(o) if a <= o.1 => o.1 = o.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// The pieces without a stretch of time.
pub fn take(l: Vec<(i64, i64)>, x: (i64, i64)) -> Vec<(i64, i64)> {
    l.into_iter().flat_map(|(a, b)| [(a, b.min(x.0)), (a.max(x.1), b)]).filter(|(a, b)| b > a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces() {
        let l = add(vec![(0, 10)], (20, 30));
        assert_eq!(l, [(0, 10), (20, 30)]);
        assert_eq!(add(l.clone(), (8, 22)), [(0, 30)]);
        assert_eq!(take(l, (5, 25)), [(0, 5), (25, 30)]);
        assert_eq!(take(vec![(0, 10)], (3, 5)), [(0, 3), (5, 10)]);
    }
}
