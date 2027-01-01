//! A month as weeks that go on without a break, and the small one at the side.

use crate::plan::{Change, Occ, Shows};
use crate::{Calendar, Draft, Near};
use jiff::civil::Date;
use std::collections::{BTreeMap, HashMap};
use umodo_formats::time::Now;
use umodo_formats::types::record::{DAY, HOUR};
use umodo_formats::words::day::{add_days, monday, say};
use umodo_formats::words::hour;
use umodo_sdk::color::theme;
use umodo_sdk::kit::{Period, Scale, at_day, day_of, day_start, ms_of_day, wall};
use umodo_sdk::parts::kit::{Stay, WeekDid, WeekOver, Weeks};
use umodo_sdk::parts::{Month, pop};
use umodo_sdk::ui::Ui;
use umodo_sdk::{Area, Cx};

/// The days that it is on, the first and the last one.
fn on(o: &Occ, now: &Now) -> (Date, Date) {
    o.days.unwrap_or_else(|| (day_of(o.start, now), day_of((o.end - 1).max(o.start), now)))
}

impl Calendar {
    pub fn month_main(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) -> Option<Near> {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let p = self.ex.period(area)?;
        let numbers = cx.call("setting", serde_json::json!({"name": "weeks"})).ok().and_then(|v| v.as_bool()).unwrap_or(true);
        let find = self.find(area);
        let chosen = self.sights.get(&area)?.chosen.clone();
        let (from, to) = Weeks::span(p.day);
        let l = self.plan.between(cx, day_start(from, &now), day_start(to, &now));
        let draft = self.drafts(area);
        let mut found: HashMap<u64, Occ> = HashMap::new();
        let mut ids = HashMap::new();
        let mut stays = vec![];
        for o in l.iter().chain(&draft) {
            let id = crate::days::hash(o.key());
            let (a, b) = on(o, &now);
            stays.push(Stay {
                id,
                from: a,
                to: b,
                at: if o.days.is_some() { String::new() } else { hour(wall(o.start, &now), false) },
                text: if o.title.is_empty() { "New event".into() } else { o.title.clone() },
                icon: o.icon.clone(),
                color: theme().hue(o.hue),
                about: format!("{}{}", self.say_time(o, &now), if o.place.is_empty() { String::new() } else { format!("\n{}", o.place) }),
                faint: Self::is_faint(o, &find),
                fixed: false,
            });
            ids.insert(o.key(), id);
            found.insert(id, o.clone());
        }
        let lit = chosen.as_ref().and_then(|c| ids.get(c)).copied();
        let mut month = p.day;
        let done = Weeks::new("month", &mut month, today, stays).chosen(lit).day(Some(p.day)).numbers(numbers).show(ui);
        if month != p.day {
            self.ex.set_period(area, Period::new(p.scale, month));
        }
        self.over = match done.over { WeekOver::Stay(_) => "event", WeekOver::Nothing => "", _ => "day" };
        let there = |id: &u64| found.get(id).filter(|o| !o.id.is_empty());
        let mut moved = None;
        match done.did {
            Some(WeekDid::Clicked(id) | WeekDid::Menu(id)) => if let Some(o) = there(&id) { self.pick(area, o, false) },
            Some(WeekDid::Double(id)) => if let Some(o) = there(&id) { self.pick(area, o, true) },
            Some(WeekDid::Day(d)) => {
                (self.draft, self.short) = (None, None);
                // A day beside the month would bring another month into sight.
                if (d.year(), d.month()) == (p.day.year(), p.day.month()) || ui.available_width() < 480.0 {
                    self.ex.set_period(area, Period::new(p.scale, d));
                }
            }
            Some(WeekDid::DayDouble(d)) => self.draft = Some(Draft::whole(area, d, d, &self.plan, &now)),
            Some(WeekDid::New { from, to }) => self.draft = Some(Draft::whole(area, from, to, &self.plan, &now)),
            Some(WeekDid::Open(d)) => self.show(area, "Day", Some(d)),
            Some(WeekDid::Moved { id, by }) => if let Some(o) = found.get(&id) {
                let c = match o.days {
                    Some((a, b)) => Change::Days(add_days(a, by), add_days(b, by)),
                    None => {
                        let a = at_day(add_days(day_of(o.start, &now), by), ms_of_day(o.start, &now), &now);
                        Change::Time(a, a + o.long())
                    }
                };
                match (&c, &mut self.draft) {
                    (Change::Days(a, b), Some(d)) if o.id.is_empty() => d.form.days = Some((*a, *b)),
                    (Change::Time(a, b), Some(d)) if o.id.is_empty() => (d.form.start, d.form.end) = (*a, *b),
                    _ => moved = Some((o.clone(), c)),
                }
            },
            _ => (),
        }
        if let Some((o, c)) = moved {
            self.change(cx, area, &o, c);
        }
        if done.response.secondary_clicked() {
            self.menu = if let WeekOver::Stay(id) = done.over { there(&id).cloned() } else { None };
        }
        if let Some(o) = self.menu.clone() {
            pop::context_menu(&done.response, |ui| self.occ_menu(ui, cx, area, &o));
        }
        Some(Near { shown: done.response, ids })
    }

    pub fn say_time(&self, o: &Occ, now: &Now) -> String {
        let today = day_of(now.at, now);
        match o.days {
            Some((a, b)) if a == b => "All day".into(),
            Some((a, b)) => format!("{} to {}", say(a, today), say(b, today)),
            None => format!("{} to {}", hour(wall(o.start, now), false), hour(wall(o.end, now), false)),
        }
    }

    /// The small month at the side. Dragging over days shows them side by side.
    pub fn small_month(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let Some(p) = self.ex.period(area) else { return };
        let range = self.sights.get(&area).and_then(|s| s.range);
        // It goes where the area goes.
        let mut month = self.small.filter(|s| s.1 == p.day).map_or(p.day.first_of_month(), |s| s.0);
        let first = monday(month.first_of_month());
        let l = self.plan.between(cx, day_start(first, &now), day_start(add_days(first, 42), &now));
        let mut full: BTreeMap<Date, i64> = BTreeMap::new();
        for (a, b) in l.iter().filter(|o| o.days.is_none() && o.shows != Shows::Free).flat_map(|o| o.pieces()) {
            *full.entry(day_of(a, &now)).or_default() += (b - a).min(DAY);
        }
        let (a, b) = range.unwrap_or_else(|| match p.scale {
            Scale::Month | Scale::Year => (p.day, p.day),
            _ => (p.days().0, add_days(p.days().1, -1)),
        });
        let full = full.into_iter().map(|(d, us)| (d, (us as f32 / (8 * HOUR) as f32).min(1.0)));
        let did = Month::new(&mut month, day_of(now.at, &now)).drags().tip("Darker days are fuller. Drag over several days to see them side by side").chosen(a, b).full(full).show(ui);
        self.small = Some((month, p.day));
        match did {
            Some((a, b)) if a == b => {
                if let Some(s) = self.sights.get_mut(&area) {
                    s.range = None;
                }
                self.ex.set_period(area, Period::new(p.scale, a));
            }
            Some((a, b)) => {
                self.show(area, "Week", Some(a));
                if let Some(s) = self.sights.get_mut(&area) {
                    s.range = Some((a, b));
                }
            }
            None => (),
        }
    }
}
