//! What an event is made of: in a panel, and the first part of it beside a block.

use crate::plan::{Change, Occ, Of, Shows, Which, obj};
use crate::repeat::{Repeat, Unit};
use crate::{Calendar, Draft};
use egui::{Ui, pos2};
use metalcore::widgets::time::{add_days, days_between};
use metalcore::{Btn, Choice, Day, Drop, Field, Metal, Num, Pop, Tags, TimeBox, pop, toggle};
use serde_json::{Map, Value, json};
use trakore::{HOUR, MINUTE};
use umodo_formats::time::{Now, utc_text};
use umodo_kit::{Thing, at_day, day_of, day_start, ms_of_day};
use umodo_sdk::{Area, Cx};

/// What can be said about an event.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub days: Option<(jiff::civil::Date, jiff::civil::Date)>,
    pub repeats: Option<Repeat>,
    pub calendar: String,
    pub place: String,
    pub people: Vec<String>,
    /// Minutes before it.
    pub reminders: Vec<i64>,
    pub shows: Shows,
    pub notes: String,
    pub tags: Vec<String>,
}

/// "10 min before"
pub fn say_before(m: i64) -> String {
    match m {
        0 => "When it starts".into(),
        m if m % 1440 == 0 => format!("{} day{} before", m / 1440, if m == 1440 { "" } else { "s" }),
        m if m % 60 == 0 => format!("{} h before", m / 60),
        m => format!("{m} min before"),
    }
}

pub fn read_before(s: &str) -> Option<i64> {
    let s = s.trim().to_lowercase();
    if s.contains("start") || s == "0" {
        return Some(0);
    }
    let n: f64 = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().ok()?;
    let u = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ');
    Some((n * if u.starts_with('h') { 60.0 } else if u.starts_with('d') { 1440.0 } else if u.starts_with('w') { 10080.0 } else { 1.0 }).round() as i64)
}

impl Form {
    pub fn of(o: &Occ, t: Option<&Thing>) -> Form {
        let mut f = Form { title: o.title.clone(), start: o.start, end: o.end, days: o.days, calendar: o.calendar.clone(), place: o.place.clone(), people: o.people.clone(), shows: o.shows, ..Default::default() };
        if let Some(t) = t {
            f.repeats = Repeat::read(t.whole("repeats"));
            f.reminders = t.whole("reminders").as_array().map(|a| a.iter().filter_map(|v| v.as_f64().map(|v| v as i64)).collect()).unwrap_or_else(|| t.number("reminders").map(|v| v as i64).into_iter().collect());
            f.notes = t.text("notes").into();
            f.tags = t.list("tag");
        }
        f
    }

    /// What is different, without the time.
    fn infos(&self, was: &Form) -> Map<String, Value> {
        let mut m = Map::new();
        let mut say = |k: &str, new: Value, old: Value| if new != old { m.insert(k.into(), new); };
        let text = |s: &str| if s.is_empty() { Value::Null } else { json!(s) };
        let list = |l: &[String]| if l.is_empty() { Value::Null } else { json!(l) };
        say("title", text(&self.title), text(&was.title));
        say("calendar", text(&self.calendar), text(&was.calendar));
        say("place", text(&self.place), text(&was.place));
        say("notes", text(&self.notes), text(&was.notes));
        say("people", list(&self.people), list(&was.people));
        say("tag", list(&self.tags), list(&was.tags));
        let shows = |s: Shows| if s == Shows::Busy { Value::Null } else { json!(s.name()) };
        say("shows", shows(self.shows), shows(was.shows));
        let rem = |l: &[i64]| if l.is_empty() { Value::Null } else { json!(l) };
        say("reminders", rem(&self.reminders), rem(&was.reminders));
        let rep = |r: &Option<Repeat>| r.as_ref().map_or(Value::Null, Repeat::write);
        say("repeats", rep(&self.repeats), rep(&was.repeats));
        m
    }

    /// All of it, for a new one.
    pub fn whole(&self) -> Map<String, Value> {
        let mut m = self.infos(&Form::default());
        match self.days {
            Some((a, b)) => m.extend(obj(json!({"start": a.to_string(), "end": b.to_string(), "all-day": true}))),
            None => m.extend(obj(json!({"start": utc_text(self.start), "end": utc_text(self.end)}))),
        }
        m
    }
}

impl Calendar {
    /// The rows of the editor: the first four, or all.
    fn rows(&mut self, ui: &mut Ui, now: &Now, f: &mut Form, of: Of, all: bool, fresh: bool) -> bool {
        let w = ui.available_width();
        let today = day_of(now.at, now);
        let mut enter = false;
        if of == Of::Event || of == Of::Task {
            let r = Field::new(&mut f.title).faint("Title").wide(w).focus(fresh).show(ui);
            enter = r.entered;
        } else {
            ui.strong_text(&f.title);
        }
        let day = |ui: &mut Ui, d: jiff::civil::Date, tip: &str| {
            let mut x = Some(d);
            Day::new(&mut x, today).tip(tip).show(ui);
            x.unwrap_or(d)
        };
        if let Some((a, b)) = f.days {
            metalcore::row(ui, |ui| {
                ui.faint("From");
                let x = day(ui, a, "The first day");
                if x != a {
                    f.days = Some((x, add_days(x, days_between(a, b))));
                }
            });
            metalcore::row(ui, |ui| {
                ui.faint("To");
                let y = day(ui, b, "The last day");
                if y != b {
                    f.days = f.days.map(|d| (d.0, y.max(d.0)));
                }
            });
        } else {
            let (da, db) = (day_of(f.start, now), day_of(f.end, now));
            let long = f.end - f.start;
            metalcore::row(ui, |ui| {
                ui.faint("From");
                let x = day(ui, da, "The day it starts");
                let mut ms = ms_of_day(f.start, now);
                let c = TimeBox::new(&mut ms).tip("When it starts").show(ui).changed();
                if c || x != da {
                    f.start = at_day(x, ms, now);
                    f.end = f.start + long;
                }
            });
            metalcore::row(ui, |ui| {
                ui.faint("To");
                let y = if db != da { day(ui, db, "The day it ends") } else { db };
                let mut ms = ms_of_day(f.end, now);
                let c = TimeBox::new(&mut ms).tip("When it ends").show(ui).changed();
                if c || y != db {
                    let e = at_day(y, ms, now);
                    // A time before it starts is one of the next day.
                    f.end = if e <= f.start { at_day(add_days(y, 1), ms, now) } else { e };
                }
                ui.faint(&metalcore::widgets::lanes::duration((f.end - f.start) as f64));
            });
        }
        if of == Of::Meal {
            return enter;
        }
        let mut whole = f.days.is_some();
        if toggle::switch(ui, &mut whole, "All day").changed() {
            if whole {
                f.days = Some((day_of(f.start, now), day_of(f.end - 1, now)));
            } else if let Some((a, _)) = f.days.take() {
                f.start = day_start(a, now) + 9 * HOUR;
                f.end = f.start + HOUR;
            }
        }
        self.repeats(ui, f, now);
        if of != Of::Event {
            return enter;
        }
        let l: Vec<(String, String)> = self.plan.calendars().iter().map(|c| (c.id.clone(), c.title().to_string())).collect();
        let mut n = l.iter().position(|c| c.0 == f.calendar);
        metalcore::row(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, self.theme.row()), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 4.5, self.theme.hue(self.plan.hue(&f.calendar)));
            Drop::new(l.iter().map(|c| Choice::new("", c.1.as_str()))).faint("Calendar").tip("Which calendar it is in").wide(ui.available_width()).show(ui, &mut n);
        });
        if let Some(n) = n {
            f.calendar = l[n].0.clone();
        }
        if !all {
            return enter;
        }
        Field::new(&mut f.place).icon("map-pin").faint("Place").wide(w).show(ui);
        ui.ent("users", "People");
        let mut known: Vec<String> = self.plan.items.of("event").flat_map(|e| e.list("people")).collect();
        known.sort();
        known.dedup();
        Tags { faint: "Name", known: &known, hue: Some(280.0) }.show(ui, &mut f.people);
        ui.ent("bell", "Reminders");
        let mut l: Vec<String> = f.reminders.iter().map(|m| say_before(*m)).collect();
        let known: Vec<String> = [0, 5, 10, 30, 60, 120, 1440, 10080].iter().map(|m| say_before(*m)).collect();
        if (Tags { faint: "10 min before", known: &known, hue: Some(50.0) }).show(ui, &mut l) {
            f.reminders = l.iter().filter_map(|s| read_before(s)).collect();
            f.reminders.sort();
            f.reminders.dedup();
        }
        metalcore::row(ui, |ui| {
            ui.faint("Shows as");
            let mut n = f.shows as usize;
            if toggle::cycle(ui, &mut n, &Shows::ALL).clicked() {
                f.shows = [Shows::Busy, Shows::Free, Shows::Tentative][n % 3];
            }
        });
        Field::new(&mut f.notes).faint("Notes").lines(5).wide(w).show(ui);
        ui.ent("tag", "Tags");
        let mut known: Vec<String> = self.plan.items.of("event").flat_map(|e| e.list("tag")).collect();
        known.sort();
        known.dedup();
        Tags { faint: "Tag", known: &known, hue: Some(200.0) }.show(ui, &mut f.tags);
        enter
    }

    fn repeats(&mut self, ui: &mut Ui, f: &mut Form, now: &Now) {
        let id = ui.scope_id().with("own-rule");
        let first = f.days.map_or(day_of(f.start, now), |d| d.0);
        let simple: Vec<Repeat> = ["day", "weekday", "week", "month", "year"].iter().filter_map(|s| Repeat::read(&json!(s))).collect();
        let at = f.repeats.as_ref().and_then(|r| simple.iter().position(|s| s == r));
        let mut own = f.repeats.is_some() && (at.is_none() || ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false));
        let mut n = Some(if own { 6 } else { at.map_or(0, |a| a + 1) });
        let was = n;
        let mut l = vec![Choice::new("", "Never")];
        l.extend(simple.iter().map(|s| Choice::new("", s.say())));
        l.push(Choice::new("sliders-horizontal", "A rule of its own"));
        metalcore::row(ui, |ui| {
            ui.ent("repeat", "Repeats");
            Drop::new(l).tip("When it happens again").wide(ui.available_width()).show(ui, &mut n);
        });
        if n != was {
            own = n == Some(6);
            f.repeats = match n {
                Some(0) | None => None,
                Some(6) => Some(f.repeats.clone().unwrap_or(Repeat { unit: Unit::Week, days: vec![crate::repeat::weekday(first) as u8], ..Default::default() })),
                Some(k) => simple.get(k - 1).cloned(),
            };
            ui.data_mut(|d| d.insert_temp(id, own));
        }
        let Some(r) = f.repeats.as_mut().filter(|_| own) else { return };
        ui.indent("rule", |ui| {
            metalcore::row(ui, |ui| {
                ui.faint("Every");
                let mut e = r.every as f64;
                ui.add(Num::new(&mut e).step(1.0).range(1.0, 99.0));
                r.every = e as u32;
                let many = r.every != 1;
                let names: Vec<String> = ["day", "week", "month", "year"].iter().map(|s| if many { format!("{s}s") } else { s.to_string() }).collect();
                let mut n = Some(r.unit as usize);
                Drop::new(names.iter().map(|s| Choice::new("", s.as_str()))).tip("How often").show(ui, &mut n);
                r.unit = [Unit::Day, Unit::Week, Unit::Month, Unit::Year][n.unwrap_or(0)];
            });
            if r.unit == Unit::Week {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                    for (n, name) in metalcore::widgets::graph::WEEKDAYS.iter().enumerate() {
                        let on = r.days.contains(&(n as u8));
                        if ui.add(Btn::new(&name[..2]).small().on(on).tip("On this day")).clicked() {
                            if on { r.days.retain(|d| *d != n as u8) } else { r.days.push(n as u8); r.days.sort(); }
                        }
                    }
                });
            } else {
                r.days.clear();
            }
            metalcore::row(ui, |ui| {
                ui.faint("Ends");
                let mut n = Some(if r.until.is_some() { 1 } else if r.count.is_some() { 2 } else { 0 });
                let was = n;
                Drop::new(["Never", "On a day", "After some times"].map(|s| Choice::new("", s))).tip("When it stops").show(ui, &mut n);
                if n != was {
                    r.until = (n == Some(1)).then(|| add_days(first, 90).to_string());
                    r.count = (n == Some(2)).then_some(10);
                }
                if let Some(u) = &mut r.until {
                    let mut d = u.parse().ok();
                    if Day::new(&mut d, day_of(now.at, now)).tip("The last day").show(ui).changed() && let Some(d) = d {
                        *u = d.to_string();
                    }
                }
                if let Some(c) = &mut r.count {
                    let mut x = *c as f64;
                    ui.add(Num::new(&mut x).step(1.0).range(1.0, 999.0));
                    *c = x as u32;
                }
            });
        });
    }

    /// The form of what is selected. It is written down once nobody types in it any more.
    fn edit(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, o: &Occ, all: bool, fresh: bool) -> bool {
        let now = cx.now();
        let key = o.key();
        let is = Form::of(o, self.plan.items.get(&o.id));
        let mut e = match self.open_form.take() {
            // Something else has changed it meanwhile, or another one is selected.
            Some(f) if f.0 == key && (f.1 == is || self.ask.is_some()) => f,
            Some(f) => {
                if f.1 != f.2 && self.ask.is_none() && f.0 != key {
                    let old = self.plan.find(cx, &f.0);
                    if let Some(old) = old {
                        self.write(cx, area, &old, &f.1, &f.2);
                    }
                }
                (key.clone(), is.clone(), is)
            }
            None => (key.clone(), is.clone(), is),
        };
        let enter = ui.push_id(&key, |ui| self.rows(ui, &now, &mut e.2, o.of, all, fresh)).inner;
        let (was, new) = (e.1.clone(), e.2.clone());
        self.open_form = Some(e);
        if was != new && self.ask.is_none() && (enter || !metalcore::is_writing(ui.ctx())) {
            self.write(cx, area, o, &was, &new);
            if self.ask.is_none() {
                self.open_form = None;
            }
        }
        enter
    }

    fn write(&mut self, cx: &mut Cx, area: Area, o: &Occ, was: &Form, new: &Form) {
        if o.of == Of::Meal && (new.start, new.end) != (was.start, was.end) {
            return self.change(cx, area, o, Change::Time(new.start, new.end));
        }
        let mut m = new.infos(was);
        let time = (new.start, new.end, new.days) != (was.start, was.end, was.days);
        // A new rule is always for all of them.
        if m.contains_key("repeats") && (o.repeats || new.repeats.is_some()) {
            if let Some(k) = self.plan.change(cx, o, &Change::Infos(m), Which::All) {
                self.choose(area, &k);
            }
            m = Map::new();
        }
        if time {
            let c = match new.days { Some((a, b)) => Change::Days(a, b), None => Change::Time(new.start, new.end) };
            if m.is_empty() {
                self.change(cx, area, o, c);
            } else if let Some(k) = self.plan.change(cx, o, &c, Which::All) {
                self.choose(area, &k);
            }
        }
        if !m.is_empty() {
            let at = self.sights.get(&area).and_then(|s| s.chosen.clone()).and_then(|k| self.plan.find(cx, &k)).unwrap_or(o.clone());
            self.change(cx, area, &at, Change::Infos(m));
        }
    }

    /// Does it, or asks first which ones are meant.
    pub fn change(&mut self, cx: &mut Cx, area: Area, o: &Occ, c: Change) {
        if o.repeats {
            self.ask = Some((o.clone(), c, area));
            return;
        }
        if let Some(k) = self.plan.change(cx, o, &c, Which::All) {
            self.choose(area, &k);
            if self.short.as_ref().is_some_and(|s| s.0 == o.key()) {
                self.short = self.short.take().map(|s| (k, s.1));
            }
        } else if c == Change::Gone {
            self.short = None;
            if let Some(s) = self.sights.get_mut(&area) {
                s.chosen = None;
            }
        }
    }

    /// "This one", "This and all later ones", "All of them".
    pub fn ask_which(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some((o, c, area)) = self.ask.clone() else { return };
        let mut which = None;
        let p = Pop::quick("which").wide(260.0).show(ui.ctx(), |ui| {
            ui.head("repeat", &format!("\"{}\" repeats", o.title));
            ui.faint(if c == Change::Gone { "Which ones are to go?" } else { "Which ones are to change?" });
            ui.add_space(4.0);
            for (w, text, tip) in [(Which::One, "This one", "The others stay as they are"), (Which::Later, "This and all later ones", "Those before stay as they are"), (Which::All, "All of them", "Those before too")] {
                if ui.add(Btn::new(text).wide(ui.available_width()).left().tip(tip)).clicked() {
                    which = Some(w);
                }
            }
        });
        if let Some(w) = which {
            self.ask = None;
            self.open_form = None;
            let k = self.plan.change(cx, &o, &c, w);
            self.short = None;
            match k {
                Some(k) => self.choose(area, &k),
                None => if let Some(s) = self.sights.get_mut(&area) { s.chosen = None },
            }
        } else if p.ended.is_some() {
            self.ask = None;
            self.open_form = None;
        }
    }

    pub fn event_editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(o) = self.sights.get(&area).and_then(|s| s.chosen.clone()).and_then(|k| self.plan.find(cx, &k)) else {
            metalcore::show::nothing(ui, "calendar-plus", "Nothing is selected", "Click an event to see all of it, or drag over free time to make one.");
            return;
        };
        if o.of != Of::Event {
            let n = Of::OTHERS.iter().find(|x| x.0 == o.of).map_or(("", ""), |x| (x.1, x.2));
            metalcore::show::chip(ui, n.1, n.0, Some(o.hue));
        }
        self.edit(ui, cx, area, &o, true, false);
        if o.of == Of::Meal && !o.place.is_empty() {
            ui.faint(&o.place);
        }
        ui.add_space(6.0);
        metalcore::row(ui, |ui| {
            if ui.add(Btn::new(if o.of == Of::Event { "Delete" } else { "Take its time away" }).icon(if o.of == Of::Event { "trash-2" } else { "calendar-x" }).hot("Delete").danger().tip(if o.of == Of::Event { "Ctrl+Z brings it back" } else { "It stays in its own app" })).clicked() {
                self.change(cx, area, &o, Change::Gone);
            }
            if o.of == Of::Event && ui.btn("copy-plus", "Duplicate", "The same once more, a week later").clicked() {
                self.duplicate(cx, area, &o);
            }
        });
    }

    pub fn duplicate(&mut self, cx: &mut Cx, area: Area, o: &Occ) {
        let mut f = Form::of(o, self.plan.items.get(&o.id));
        f.repeats = None;
        f.days = f.days.map(|(a, b)| (add_days(a, 7), add_days(b, 7)));
        (f.start, f.end) = (f.start + 7 * 24 * HOUR, f.end + 7 * 24 * HOUR);
        if let Some(id) = self.plan.items.make(cx, "event", f.whole(), "The copy is gone") {
            self.choose(area, &format!("{id}@{}", f.start));
        }
    }

    /// The first rows beside a block: for a new event, or after two clicks.
    pub fn short_editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        if self.draft.as_ref().is_some_and(|d| d.area == area) {
            let Some(mut d) = self.draft.take() else { return };
            let fresh = d.fresh > 0;
            d.fresh = d.fresh.saturating_sub(1);
            if fresh {
                ui.ctx().request_repaint();
            }
            let mut more = false;
            let mut pp = Pop::long("draft", "calendar-plus", "New event").wide(290.0).confirm(Some("Add")).can(!d.form.title.trim().is_empty());
            if let Some(p) = d.at {
                pp = pp.at(p + egui::vec2(8.0, 0.0));
            }
            let mut form = d.form.clone();
            let p = pp.show(ui.ctx(), |ui| {
                let enter = self.rows(ui, &now, &mut form, Of::Event, false, fresh);
                more = ui.btn("panel-right", "Everything else", "Adds it, and opens the rest at the side").clicked();
                enter
            });
            d.form = form;
            let named = !d.form.title.trim().is_empty();
            let done = matches!(p.ended, Some(pop::Ended::Done)) || p.inner || more || matches!(p.ended, Some(pop::Ended::Left)) && named && !ui.input(|i| i.key_pressed(egui::Key::Escape));
            if done && (named || more) {
                if d.form.calendar.is_empty() {
                    d.form.calendar = self.plan.items.make(cx, "calendar", obj(json!({"title": "Calendar", "hue": 205.0})), "").unwrap_or_default();
                }
                if !named {
                    d.form.title = "New event".into();
                }
                if let Some(id) = self.plan.items.make(cx, "event", d.form.whole(), "The event is gone") {
                    let start = d.form.days.map_or(d.form.start, |x| day_start(x.0, &now));
                    self.choose(area, &format!("{id}@{start}"));
                }
                if more {
                    cx.say(umodo_sdk::Say::Section { area, name: "event".into(), show: Some(true) });
                }
            } else if p.ended.is_none() {
                self.draft = Some(d);
            }
            return;
        }
        let Some((key, at)) = self.short.clone() else { return };
        let Some(o) = self.plan.find(cx, &key) else { self.short = None; return };
        let mut more = false;
        let p = Pop::long("short", "calendar", "Event").wide(290.0).at(if at.x.is_finite() { at + egui::vec2(8.0, 0.0) } else { pos2(200.0, 200.0) }).show(ui.ctx(), |ui| {
            let enter = self.edit(ui, cx, area, &o, false, false);
            more = ui.btn("panel-right", "Everything else", "Opens the rest at the side").clicked();
            enter
        });
        if more {
            cx.say(umodo_sdk::Say::Section { area, name: "event".into(), show: Some(true) });
        }
        if p.ended.is_some() || p.inner || more {
            self.short = None;
        }
    }

    /// The menu of an event.
    pub fn occ_menu(&mut self, ui: &mut Ui, cx: &mut Cx, o: &Occ) {
        let Some(area) = self.ex.area(None) else { return };
        pop::menu_title(ui, &o.title);
        if o.of == Of::Event {
            for (n, s) in Shows::ALL.iter().enumerate() {
                if pop::menu_check(ui, o.shows as usize == n, s.1, "").clicked() {
                    self.change(cx, area, o, Change::Infos(obj(json!({"shows": if n == 0 { Value::Null } else { json!(s.1.to_lowercase()) }}))));
                }
            }
            pop::menu_line(ui);
            let l: Vec<(String, String)> = self.plan.calendars().iter().map(|c| (c.id.clone(), c.title().to_string())).collect();
            pop::submenu(ui, "calendars", "Move to", |ui| {
                for (id, t) in &l {
                    if pop::menu_check(ui, *id == o.calendar, t, "").clicked() {
                        self.change(cx, area, o, Change::Infos(obj(json!({"calendar": id}))));
                    }
                }
            });
            if pop::menu_item(ui, "copy-plus", "Duplicate", "").clicked() {
                self.duplicate(cx, area, o);
            }
        }
        if pop::menu_danger(ui, if o.of == Of::Event { "trash-2" } else { "calendar-x" }, if o.of == Of::Event { "Delete" } else { "Take its time away" }, "Delete").clicked() {
            self.change(cx, area, o, Change::Gone);
        }
    }
}

impl Draft {
    pub fn new(area: Area, a: i64, b: i64, plan: &crate::plan::Plan, at: Option<egui::Pos2>) -> Draft {
        Draft { area, form: Form { start: a, end: b.max(a + 5 * MINUTE), calendar: plan.usual_calendar(), ..Default::default() }, at, fresh: 3 }
    }
    pub fn whole(area: Area, d: jiff::civil::Date, plan: &crate::plan::Plan, now: &Now, at: Option<egui::Pos2>) -> Draft {
        Draft { area, form: Form { start: day_start(d, now), end: day_start(add_days(d, 1), now), days: Some((d, d)), calendar: plan.usual_calendar(), ..Default::default() }, at, fresh: 3 }
    }
    pub fn occ(&self, hue: f32) -> Occ {
        let f = &self.form;
        Occ { title: f.title.clone(), start: f.start, end: f.end, days: f.days, hue, calendar: f.calendar.clone(), shows: f.shows, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminders() {
        for m in [0, 5, 60, 90, 1440, 2880] {
            assert_eq!(read_before(&say_before(m)), Some(m));
        }
        assert_eq!(read_before("1.5 h"), Some(90));
    }
}
