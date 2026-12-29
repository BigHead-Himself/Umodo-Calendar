//! Calendar: events, and whatever else has a time in other apps.

pub mod days;
pub mod editor;
pub mod ics;
pub mod month;
pub mod plan;
pub mod repeat;
pub mod side;

use crate::editor::Form;
use crate::plan::{Change, Occ, Of, Plan, Shows, obj};
use crate::side::Naming;
use egui::{Pos2, Ui};
use jiff::civil::Date;
use metalcore::widgets::time::add_days;
use metalcore::{Btn, Choice, Drop, Pop, Theme, th};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use trakore::{DAY, HOUR, MINUTE, SECOND};
use umodo_explore::{Did, Explorer, InfoKind, Item, Kind, Listed, Saved, Shown};
use umodo_formats::time::utc_text;
use umodo_formats::types::info::ViewKind;
use umodo_kit::{Period, Quick, Scale, Timed, day_of, day_start};
use umodo_sdk::{App, Area, Command, Context, Cx, Division, Edge, Manifest, Panel, Run, Section, SetBy, Setting, View};

/// The saved searches, and how much time they show.
pub const SEEKS: [(&str, Scale); 5] = [("Day", Scale::Day), ("Week", Scale::Week), ("Month", Scale::Month), ("Agenda", Scale::Day), ("Year", Scale::Year)];

/// An event that isn't there yet.
#[derive(Clone, Debug)]
pub struct Draft {
    pub area: Area,
    pub form: Form,
    /// Where its editor stands.
    pub at: Option<Pos2>,
    /// For so many pictures the title takes the keys: a pop-up can't have them in its first one.
    pub fresh: u8,
}

pub struct Sight {
    /// The hours in sight, in microseconds since midnight.
    pub view: (f64, f64),
    /// What is selected.
    pub chosen: Option<String>,
    /// Days that were dragged over in the small month.
    pub range: Option<(Date, Date)>,
    /// How far the month was scrolled, and which one it was.
    pub scroll: f32,
    pub month: Option<Date>,
    quick: Quick,
    /// Nobody has chosen how it looks yet.
    fresh: bool,
}

pub struct Calendar {
    pub plan: Plan,
    pub ex: Timed,
    pub sights: BTreeMap<Area, Sight>,
    pub draft: Option<Draft>,
    /// The selected one is edited beside its block.
    pub short: Option<(String, Pos2)>,
    pub ask: Option<(Occ, Change, Area)>,
    pub open_form: Option<(String, Form, Form)>,
    pub menu: Option<Occ>,
    pub over: &'static str,
    pub recorded: bool,
    pub small: Option<(Date, Date)>,
    pub naming: Option<Naming>,
    pub leaving: Option<(String, String)>,
    pub task_find: String,
    pub theme: Theme,
    going: Option<Area>,
    /// What takes place now, what comes soon, and when that was looked up.
    /// The contexts of what goes on now.
    held: Vec<String>,
    reminded: i64,
}

pub fn app() -> Box<dyn App> {
    let scales = SEEKS.to_vec();
    Box::new(Calendar {
        plan: Plan::default(),
        ex: Timed::new(&["explore"], scales, list, |_, l, shelf, pics| {
            let mut e = Explorer::new(Box::new(l), shelf, pics);
            e.nothing = ("Nothing is planned".into(), "Choose another day above, or add an event.".into());
            e.extra = [("day", "Day", "calendar"), ("week", "Week", "calendar-range"), ("month", "Month", "calendar-days")].map(|(a, b, c)| (a.into(), b.into(), c.into())).to_vec();
            e
        }),
        sights: BTreeMap::new(),
        draft: None,
        short: None,
        ask: None,
        open_form: None,
        menu: None,
        over: "",
        recorded: false,
        small: None,
        naming: None,
        leaving: None,
        task_find: String::new(),
        theme: Theme::default(),
        going: None,
        held: vec![],
        reminded: 0,
    })
}

fn list() -> Listed {
    let time = |n: &str, t: &str| InfoKind::new(n, t, "clock", Shown::Time);
    Listed::new(
        vec![
            Kind::new("event", "Events", "calendar", "What takes place at a time"),
            Kind::new("task", "Tasks", "check", "Tasks that were given a time"),
            Kind::new("training", "Training", "dumbbell", "Trainings of Training's schedule"),
            Kind::new("meal", "Meals", "utensils", "Meals of Mofoods' journal"),
        ],
        vec![
            time("from", "From"),
            InfoKind::new("duration", "Duration", "timer", Shown::Duration),
            InfoKind::text("calendar", "Calendar", "calendars").filter(),
            InfoKind::text("place", "Place", "map-pin").filter(),
            InfoKind::new("people", "People", "users", Shown::Tags).filter(),
            InfoKind::text("shows", "Shows as", "circle-dot").filter().unseen(),
            InfoKind::text("repeats", "Repeats", "repeat").unseen(),
            InfoKind::tags().unseen(),
            time("to", "To").unseen(),
        ],
        &[],
    )
}

fn seeks() -> Vec<Saved> {
    vec![
        Saved::new("Day", "calendar", ViewKind::Table, "", "").extra("day").about("One day, hour by hour"),
        Saved::new("Week", "calendar-range", ViewKind::Table, "", "").extra("week").about("Seven days beside each other, or as many as there is room for"),
        Saved::new("Month", "calendar-days", ViewKind::Table, "", "").extra("month").about("Weeks below each other. It goes on without a break"),
        Saved::new("Agenda", "list", ViewKind::Table, "", "from;duration;calendar;place;people").sort("from").group("from by day").about("What comes next, day by day"),
        Saved::new("Year", "calendar-heart", ViewKind::HeatMap, "@event", "duration;calendar").axes("from", "duration").about("How full each day of the year is"),
    ]
}

fn kind_of(o: &Occ) -> &'static str {
    match o.of { Of::Event => "event", Of::Task => "task", Of::Training => "training", Of::Meal => "meal" }
}

impl Calendar {
    /// What is typed above, without what is a time in it.
    pub fn find(&self, area: Area) -> String {
        self.sights.get(&area).map_or(String::new(), |s| s.quick.text.trim().to_lowercase()).split_whitespace().take(3).collect::<Vec<_>>().join(" ")
    }

    pub fn choose(&mut self, area: Area, key: &str) {
        if let Some(s) = self.sights.get_mut(&area) {
            s.chosen = Some(key.into());
        }
        if let Some(e) = self.ex.ex.get(area) {
            e.pick(key);
        }
    }

    fn chosen(&mut self, cx: &Cx, area: Area) -> Option<Occ> {
        let k = self.sights.get(&area)?.chosen.clone()?;
        self.plan.find(cx, &k)
    }

    fn items(&mut self, cx: &Cx, p: Period, seek: Option<&str>) -> Vec<Item> {
        let now = cx.now();
        let (a, b) = if seek == Some("Agenda") { (day_start(p.day, &now), day_start(add_days(p.day, 60), &now)) } else { p.span(&now) };
        let l = self.plan.between(cx, a, b);
        l.iter()
            .map(|o| {
                let icon = if !o.icon.is_empty() { o.icon.as_str() } else { ["calendar", "check", "dumbbell", "utensils"][o.of as usize] };
                let rep = self.plan.items.get(&o.id).and_then(|t| repeat::Repeat::read(t.whole("repeats"))).map(|r| r.say()).unwrap_or_default();
                let tags = self.plan.items.get(&o.id).map(|t| t.list("tag")).unwrap_or_default();
                let cal = match o.of { Of::Event => self.plan.items.get(&o.calendar).map_or("", |c| c.title()), of => Of::OTHERS.iter().find(|x| x.0 == of).map_or("", |x| x.1) };
                let mut i = Item::new(kind_of(o), o.key(), &o.title, icon).hue(o.hue).info("from", json!(utc_text(o.start))).info("to", json!(utc_text(o.end))).info("duration", json!(o.long() / SECOND)).info("calendar", json!(cal)).info("shows", json!(Shows::ALL[o.shows as usize].1));
                for (k, v) in [("place", &o.place), ("repeats", &rep)] {
                    if !v.is_empty() {
                        i = i.info(k, json!(v));
                    }
                }
                for (k, v) in [("people", &o.people), ("tag", &tags)] {
                    if !v.is_empty() {
                        i = i.info(k, json!(v));
                    }
                }
                i
            })
            .collect()
    }

    fn seek(&mut self, area: Area) -> Option<String> {
        self.ex.ex.get(area).and_then(|e| e.shown())
    }

    /// Adds what was typed, "Dentist Friday 15:00".
    fn add_text(&mut self, cx: &mut Cx, area: Area, text: &str) {
        let now = cx.now();
        let r = umodo_kit::quick::read(text, &now, &[]);
        let day = r.day.or(self.ex.period(area).map(|p| p.day)).unwrap_or(day_of(now.at, &now));
        let mut f = Form { title: if r.title.is_empty() { "New event".into() } else { r.title.clone() }, calendar: self.plan.usual_calendar(), tags: r.tags.clone(), ..Default::default() };
        match r.from {
            Some(ms) => {
                f.start = umodo_kit::at_day(day, ms, &now);
                f.end = match (r.to, r.long) {
                    (Some(t), _) if t > ms => umodo_kit::at_day(day, t, &now),
                    (_, Some(l)) => f.start + l * 1000,
                    _ => f.start + self.long_day(cx),
                };
            }
            // Without a time, it takes the whole day.
            None => {
                f.days = Some((day, day));
                f.start = day_start(day, &now);
                f.end = f.start + DAY;
            }
        }
        f.repeats = r.every.and_then(|e| repeat::Repeat::read(&json!(e.name())));
        if f.calendar.is_empty() {
            f.calendar = self.plan.items.make(cx, "calendar", obj(json!({"title": "Calendar", "hue": 205.0})), "").unwrap_or_default();
        }
        if let Some(id) = self.plan.items.make(cx, "event", f.whole(), "The event is gone") {
            self.choose(area, &format!("{id}@{}", f.start));
            let Some(p) = self.ex.period(area) else { return };
            let (a, b) = p.days();
            if !(a <= day && day < b) {
                self.ex.set_period(cx, area, Period::new(p.scale, day));
            }
        }
    }

    fn top(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let mut new = false;
        let mut added = None;
        let before: Vec<(String, String)> = vec![];
        let Some(s) = self.sights.get_mut(&area) else { return };
        metalcore::row(ui, |ui| {
            new = ui.add(Btn::new("New event").icon("plus").main().hot("N").tip("At the next free hour of the selected day")).clicked();
            let words = umodo_kit::quick::read(&s.quick.text, &now, &[]).words(&now);
            added = s.quick.show(ui, "calendar", "Dentist Friday 15:00", &words, &before);
        });
        if new {
            self.command(cx, area, "new");
        }
        if let Some(umodo_kit::quick::Added::Text(t)) = added {
            self.add_text(cx, area, &t);
        }
    }

    fn strip(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let seek = self.seek(area);
        let Some(p) = self.ex.period(area) else { return };
        let (a, b) = p.days();
        let l = self.plan.between(cx, day_start(add_days(a, -45), &now), day_start(add_days(b, 45), &now));
        let full: std::collections::HashSet<Date> = l.iter().map(|o| day_of(o.start, &now)).collect();
        let mut to = None;
        let mut ex = std::mem::replace(&mut self.ex, Timed::new(&[], vec![], list, |_, l, s, p| Explorer::new(Box::new(l), s, p)));
        ex.strip(ui, cx, area, &[p.scale], &now, &|d| full.contains(&d), |ui| {
            let wide = 430.0;
            let room = ui.available_width();
            if room > wide {
                ui.add_space(room - wide);
                for (n, s) in SEEKS.iter().enumerate() {
                    if ui.add(Btn::new(s.0).on(seek.as_deref() == Some(s.0)).tip(["One day", "A week", "A month", "What comes next", "A year"][n]).hot(["F1", "F2", "F3", "F4", "F5"][n])).clicked() {
                        to = Some(s.0);
                    }
                }
            } else {
                let mut n = SEEKS.iter().position(|s| seek.as_deref() == Some(s.0));
                let was = n;
                Drop::new(SEEKS.iter().map(|s| Choice::new("", s.0))).faint("View").tip("How much is in sight").show(ui, &mut n);
                if n != was {
                    to = n.map(|n| SEEKS[n].0);
                }
            }
        });
        self.ex = ex;
        if self.ex.period(area) != Some(p) && let Some(s) = self.sights.get_mut(&area) {
            s.range = None;
        }
        if let Some(t) = to {
            self.show(cx, area, t, None);
        }
        // Go to a date.
        if self.going == Some(area) {
            let mut month = p.day.first_of_month();
            let id = egui::Id::unique("go-to-month");
            if let Some(m) = ui.data(|d| d.get_temp::<Date>(id)) {
                month = m;
            }
            let mut day = None;
            let r = Pop::quick("go-to").show(ui.ctx(), |ui| {
                day = metalcore::widgets::time::calendar(ui, &mut month, Some(p.day), day_of(now.at, &now), &|d| full.contains(&d));
            });
            ui.data_mut(|d| d.insert_temp(id, month));
            if day.is_some() || r.ended.is_some() {
                self.going = None;
                ui.data_mut(|d| d.remove::<Date>(id));
            }
            if let Some(d) = day {
                self.ex.set_period(cx, area, Period::new(p.scale, d));
            }
        }
    }

    /// The events in sight one after the other.
    fn walk(&mut self, cx: &mut Cx, area: Area, by: i64) {
        let now = cx.now();
        let Some(p) = self.ex.period(area) else { return };
        let (mut a, mut b) = p.span(&now);
        let c = self.chosen(cx, area);
        if let Some(c) = &c {
            (a, b) = (a.min(c.start - 14 * DAY), b.max(c.start + 14 * DAY));
        }
        let l = self.plan.between(cx, a, b);
        let at = match &c {
            Some(c) => l.iter().position(|o| o.key() == c.key()).map_or(0, |n| n as i64 + by),
            None => l.partition_point(|o| o.start < now.at.max(p.span(&now).0)) as i64,
        };
        let Some(o) = l.get(at.clamp(0, l.len().max(1) as i64 - 1) as usize).cloned() else { return };
        let d = day_of(o.start, &now);
        let (pa, pb) = p.days();
        if !(pa <= d && d < pb) {
            self.ex.set_period(cx, area, Period::new(p.scale, d));
        }
        // Its hours come into sight.
        if let (None, Some(s)) = (o.days, self.sights.get_mut(&area)) {
            let x = umodo_kit::ms_of_day(o.start, &now) as f64 * 1000.0;
            let long = s.view.1 - s.view.0;
            if x < s.view.0 || x + (HOUR / 2) as f64 > s.view.1 {
                let from = (x - long / 3.0).clamp(0.0, DAY as f64 - long);
                s.view = (from, from + long);
            }
        }
        self.choose(area, &o.key());
    }

    fn command(&mut self, cx: &mut Cx, area: Area, name: &str) {
        let now = cx.now();
        let Some(p) = self.ex.period(area) else { return };
        if let Some(s) = SEEKS.iter().find(|s| format!("show-{}", s.0.to_lowercase()) == name) {
            return self.show(cx, area, s.0, None);
        }
        let go = |c: &mut Calendar, cx: &mut Cx, d: Date| {
            if let Some(s) = c.sights.get_mut(&area) {
                s.range = None;
            }
            c.ex.set_period(cx, area, Period::new(p.scale, d));
        };
        match name {
            "today" => go(self, cx, day_of(now.at, &now)),
            "period-next" | "period-previous" => {
                let mut q = p;
                q.step(if name == "period-next" { 1 } else { -1 });
                go(self, cx, q.day);
            }
            "day-next" => go(self, cx, add_days(p.day, 1)),
            "day-previous" => go(self, cx, add_days(p.day, -1)),
            "go-to" => self.going = Some(area),
            "event-next" => self.walk(cx, area, 1),
            "event-previous" => self.walk(cx, area, -1),
            "new" => {
                let a = self.free_hour(p.day, cx);
                self.draft = Some(Draft::new(area, a, a + self.long_day(cx), &self.plan, None));
            }
            "quick" => if let Some(s) = self.sights.get_mut(&area) { s.quick.focus = true },
            "delete" => if let Some(o) = self.chosen(cx, area) { self.change(cx, area, &o, Change::Gone) },
            "shows" => {
                if let Some(o) = self.chosen(cx, area).filter(|o| o.of == Of::Event) {
                    let n = (o.shows as usize + 1) % 3;
                    self.change(cx, area, &o, Change::Infos(obj(json!({"shows": if n == 0 { Value::Null } else { json!(Shows::ALL[n].1.to_lowercase()) }}))));
                }
            }
            "edit" => if let Some(k) = self.sights.get(&area).and_then(|s| s.chosen.clone()) { self.short = Some((k, Pos2::new(f32::NAN, 0.0))) },
            "move-up" | "move-down" | "move-left" | "move-right" | "longer" | "shorter" => {
                let Some(o) = self.chosen(cx, area) else { return };
                let q = 15 * MINUTE;
                let days = |n: i64| {
                    let f = |t: i64| umodo_kit::at_day(add_days(day_of(t, &now), n), umodo_kit::ms_of_day(t, &now), &now);
                    Change::Time(f(o.start), f(o.start) + o.long())
                };
                let c = match (name, o.days) {
                    ("move-left", Some((a, b))) => Change::Days(add_days(a, -1), add_days(b, -1)),
                    ("move-right", Some((a, b))) => Change::Days(add_days(a, 1), add_days(b, 1)),
                    ("longer", Some((a, b))) => Change::Days(a, add_days(b, 1)),
                    ("shorter", Some((a, b))) => Change::Days(a, add_days(b, -1).max(a)),
                    (_, Some(_)) => return,
                    ("move-up", _) => Change::Time(o.start - q, o.end - q),
                    ("move-down", _) => Change::Time(o.start + q, o.end + q),
                    ("move-left", _) => days(-1),
                    ("move-right", _) => days(1),
                    ("longer", _) => Change::Time(o.start, o.end + q),
                    _ => Change::Time(o.start, (o.end - q).max(o.start + q)),
                };
                self.change(cx, area, &o, c);
            }
            "taller" | "smaller" => if let Some(s) = self.sights.get_mut(&area) {
                let k = if name == "taller" { 0.8 } else { 1.25 };
                let long = ((s.view.1 - s.view.0) * k).clamp(HOUR as f64, DAY as f64);
                let mid = (s.view.0 + s.view.1) / 2.0;
                let a = (mid - long / 2.0).clamp(0.0, DAY as f64 - long);
                s.view = (a, a + long);
            },
            _ => {}
        }
    }
}

impl App for Calendar {
    fn manifest(&self) -> Manifest {
        let mut sections = umodo_explore::sections();
        sections.extend([
            Section::new("add", "New event", "plus", "Adds events, and finds those in sight").bare(),
            Section::new("period", "Period", "calendar-days", "Which days are in sight").bare(),
            Section::new("small-month", "Month", "calendar", "A small month, to go to other days"),
            Section::new("calendars", "Calendars", "calendars", "Which calendars are shown"),
            Section::new("event", "Event Editor", "pencil", "Everything about the selected event").fills(),
            Section::new("to-plan", "To Plan", "list-checks", "Tasks that have no time yet").fills(),
        ]);
        let mut explore = umodo_explore::area("explore", "Explore", "calendar", "Events by day, week, month or year", &[], &["event", "to-plan"]).up();
        for p in explore.panels.iter_mut() {
            match p.edge {
                Edge::Top => p.divisions = vec![Division::bar("add"), Division::bar("period")],
                Edge::Left => *p = Panel::at(Edge::Left).with(Division::new(226.0, &["small-month", "calendars"]).inactive(&["filters"])),
                _ => {}
            }
        }
        let c = |name: &str, title: &str, icon: &str, keys: &[&str]| Command::new(name, title, icon, keys).area("explore").group("Calendar");
        let mut own = vec![
            c("today", "Today", "calendar-check", &["T"]),
            c("period-previous", "Previous period", "chevron-left", &["Ctrl+Left", "Shift+WheelUp"]),
            c("period-next", "Next period", "chevron-right", &["Ctrl+Right", "Shift+WheelDown"]),
        ];
        for (n, s) in SEEKS.iter().enumerate() {
            own.push(c(&format!("show-{}", s.0.to_lowercase()), s.0, "calendar-days", &[&format!("F{}", n + 1)]));
        }
        own.extend([
            c("go-to", "Go to a date", "calendar-search", &["G"]),
            c("event-previous", "Previous event", "arrow-up", &["W", "Up"]).quiet(),
            c("event-next", "Next event", "arrow-down", &["S", "Down"]).quiet(),
            c("day-previous", "The day before", "arrow-left", &["A", "Left"]).quiet(),
            c("day-next", "The day after", "arrow-right", &["D", "Right"]).quiet(),
            c("new", "New event", "plus", &["N"]),
            c("quick", "Quick add", "text-cursor-input", &["Shift+N"]),
            c("edit", "Edit it here", "pencil", &["Enter", "E"]),
            c("delete", "Delete the event", "trash-2", &["Delete", "X"]),
            c("move-up", "Earlier", "arrow-up", &["Alt+W"]),
            c("move-down", "Later", "arrow-down", &["Alt+S"]),
            c("move-left", "A day earlier", "arrow-left", &["Alt+A"]),
            c("move-right", "A day later", "arrow-right", &["Alt+D"]),
            c("longer", "Longer", "unfold-vertical", &["Alt+Shift+S"]),
            c("shorter", "Shorter", "fold-vertical", &["Alt+Shift+W"]),
            c("shows", "Busy, free, tentative", "circle-dot", &["B"]),
            c("taller", "Hours taller", "zoom-in", &[]),
            c("smaller", "Hours smaller", "zoom-out", &[]),
        ]);
        let taken: Vec<String> = own.iter().flat_map(|c| c.keys.clone()).collect();
        // Those of results that mean something else here have no keys; tags move aside.
        let mut cmds = umodo_explore::commands(&["explore"]);
        for c in &mut cmds {
            c.keys.retain(|k| !taken.contains(k));
            if c.name == "item-tags" {
                c.keys = vec!["Alt+T".into()];
            }
        }
        own.append(&mut cmds);
        let mut cmds = own;
        cmds.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"));
        let mut contexts = umodo_explore::contexts();
        contexts.extend([
            Context::new("calendar:over/event", "Over an event", "The pointer is over an event. Also: end, free-time, day, all-day"),
            Context::new("calendar:now", "An event takes place", "Its value is the event's title"),
            Context::new("calendar:soon", "An event starts soon", "Within a quarter of an hour. Its value is the event's title"),
            Context::new("calendar:busy", "You are busy", "An event takes place that shows you as busy"),
        ]);
        Manifest {
            areas: vec![explore],
            sections,
            commands: cmds,
            contexts,
            settings: vec![
                Setting::new("Events", "length", "Length of a new event", "How long an event is that is made with one click", SetBy::Number { min: 5.0, max: 480.0, step: 5.0, unit: "min".into() }, json!(30)),
                Setting::new("Month", "weeks", "Numbers of the weeks", "At the left of each week", SetBy::Switch, json!(true)),
            ],
            tips: vec!["Drag over free time to make an event.".into(), "With an event selected, drag with Shift over free time to give it more, also after a gap. With Alt you take time away.".into(), "Hold Alt and turn the wheel to make the hours taller.".into()],
            awake: true,
            ..Manifest::new("calendar", "Calendar", "calendar-days", 160.0, "Events, and whatever else has a time in other apps")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        let folder = cx.call("folder", json!({"of": "stuff"})).ok().and_then(|v| v.as_str().map(|s| std::path::Path::new(s).join("assets/seeks/calendar")));
        self.ex.ex.shelve(folder.as_deref(), seeks());
        self.event(cx, "settings", &Value::Null);
        self.reminded = cx.now().at;
    }

    /// Reminders, and what goes on now. The next one is when something begins or ends.
    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        self.plan.items.keep(cx);
        let now = cx.now();
        let l = self.plan.between(cx, now.at - DAY, now.at + 8 * DAY);
        let mut next = now.at + 10 * MINUTE;
        let mut then = |t: i64| if t > now.at { next = next.min(t) };
        let mut held = vec![];
        for o in l.iter().filter(|o| o.days.is_none()) {
            for p in o.pieces() {
                then(p.0);
                then(p.1);
                if p.0 <= now.at && now.at < p.1 {
                    held.push(format!("calendar:now/{}", o.title));
                    if o.shows == Shows::Busy {
                        held.push("calendar:busy".into());
                    }
                }
            }
            then(o.start - 15 * MINUTE);
            if o.start > now.at && o.start <= now.at + 15 * MINUTE {
                held.push(format!("calendar:soon/{}", o.title));
            }
        }
        // Reminders that have come since the last time.
        for o in &l {
            let Some(t) = self.plan.items.get(&o.id).filter(|t| !t.whole("reminders").is_null()) else { continue };
            for m in Form::of(o, Some(t)).reminders {
                let at = o.start - m * MINUTE;
                then(at);
                if at > self.reminded && at <= now.at {
                    cx.remind("bell", &o.title, &if m == 0 { "now".to_string() } else { format!("in {}", editor::say_before(m).trim_end_matches(" before")) });
                }
            }
        }
        self.reminded = self.reminded.max(now.at);
        for h in &held {
            cx.context(h);
        }
        if held != self.held {
            self.held = held;
            cx.waker.wake();
        }
        Some((next - now.at) as f64 / SECOND as f64 + 0.05)
    }

    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        self.plan.past.event(name, with);
        self.plan.items.event(name);
        if name == "settings"
            && let Ok(v) = cx.call("settings", Value::Null)
        {
            let hidden: Vec<String> = v["hidden"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            if hidden != self.plan.hidden {
                self.plan.hidden = hidden;
                self.plan.hide("", false);
            }
            self.recorded = v["recorded"].as_bool().unwrap_or(false);
        }
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        let now = cx.now();
        self.plan.items.keep(cx);
        self.ex.open(a, kind, state, day_of(now.at, &now));
        let v = |n: usize| state["hours"][n].as_f64().map(|h| h * HOUR as f64);
        self.sights.insert(a, Sight { view: v(0).zip(v(1)).unwrap_or((7.0 * HOUR as f64, 21.0 * HOUR as f64)), chosen: state["event"].as_str().map(String::from), range: None, scroll: 0.0, month: None, quick: Quick::default(), fresh: state.get("seek").is_none() });
        if state.get("seek").is_none() {
            let s = state["show"].as_str().unwrap_or("Week").to_string();
            self.show(cx, a, &s, state["day"].as_str().and_then(|d| d.parse().ok()));
        }
    }

    fn close(&mut self, _: &mut Cx, a: Area) {
        self.ex.close(a);
        self.sights.remove(&a);
    }

    fn save(&self, a: Area) -> Value {
        let mut v = self.ex.save(a);
        if let (Some(s), Some(m)) = (self.sights.get(&a), v.as_object_mut()) {
            m.insert("hours".into(), json!([(s.view.0 / HOUR as f64 * 100.0).round() / 100.0, (s.view.1 / HOUR as f64 * 100.0).round() / 100.0]));
            if let Some(c) = &s.chosen {
                m.insert("event".into(), json!(c));
            }
        }
        v
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.plan.items.keep(cx);
        if !self.over.is_empty() {
            cx.context(&format!("calendar:over/{}", self.over));
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.theme = (*th(ui)).clone();
        let a = v.area;
        if v.is_main() && std::mem::take(&mut self.sights.get_mut(&a).map_or(false, |s| std::mem::take(&mut s.fresh))) && ui.available_width() < 420.0 {
            self.show(cx, a, "Agenda", None);
        }
        let seek = self.seek(a);
        let mark = self.plan.mark() ^ days::hash(&seek);
        let mut ex = std::mem::replace(&mut self.ex, Timed::new(&[], vec![], list, |_, l, s, p| Explorer::new(Box::new(l), s, p)));
        ex.fill(a, mark, |p| Some(self.items(cx, p, seek.as_deref())));
        self.ex = ex;
        match v.section() {
            "add" => v.first_row(ui, |ui| self.top(ui, cx, a)),
            "period" => self.strip(ui, cx, a),
            "small-month" => self.small_month(ui, cx, a),
            "calendars" => self.calendars_panel(ui, cx, a),
            "event" => self.event_editor(ui, cx, a),
            "to-plan" => self.to_plan(ui, cx, a),
            _ => {
                if !self.ex.ex.view(ui, cx, v) && v.is_main() {
                    match self.ex.ex.get(a).and_then(|e| e.custom.clone()).as_deref() {
                        Some("month") => self.month_main(ui, cx, a),
                        _ => self.days_main(ui, cx, a),
                    }
                }
            }
        }
        if v.is_main() {
            // The line that says when it is goes on.
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
            self.short_editor(ui, cx, a);
            self.ask_which(ui, cx);
            self.side_pops(ui, cx);
        }
        for (area, d) in self.ex.ex.did(cx) {
            match d {
                Did::Open(i, _) => {
                    if let Some((_, at)) = plan::read_key(&i.id) {
                        self.choose(area, &i.id);
                        self.show(cx, area, "Day", Some(day_of(at, &cx.now())));
                    }
                }
                Did::Picked => {
                    let id = self.ex.ex.active(Some(area)).map(|i| i.id.clone());
                    if let (Some(s), Some(id)) = (self.sights.get_mut(&area), id) {
                        s.chosen = Some(id);
                    }
                }
                _ => {}
            }
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if r.command == "undo" {
            if !self.plan.items.undo(cx) {
                cx.toast("undo-2", "There is nothing to take back");
            }
            return true;
        }
        let Some(a) = self.ex.area(r.area) else { return false };
        let custom = self.ex.ex.get(a).is_some_and(|e| e.custom.is_some());
        let other = match r.command.as_str() { "event-previous" => "item-up", "event-next" => "item-down", _ => "" };
        if !custom && !other.is_empty() {
            return self.ex.ex.run(cx, &Run { command: other.into(), args: umodo_sdk::Args(Value::Null), area: Some(a) });
        }
        if r.command.starts_with("item-") || r.command.starts_with("rate-") || r.command.starts_with("view-") || self.ex.ex.run(cx, r) {
            return self.ex.ex.run(cx, r);
        }
        self.command(cx, a, &r.command);
        true
    }
}
