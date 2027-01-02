//! Calendar: events, and whatever else has a time in other apps.

pub mod days;
pub mod editor;
pub mod ics;
pub mod month;
pub mod plan;
pub mod repeat;
pub mod side;

use crate::editor::{Form, Open};
use crate::plan::{Change, Occ, Of, Plan, Shows, obj};
use crate::side::Naming;
use jiff::civil::Date;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use umodo_formats::time::utc_text;
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::record::{DAY, HOUR, MINUTE, SECOND};
use umodo_formats::words::day::{add_days, monday, say};
use umodo_formats::words::duration;
use umodo_sdk::explore::{Did, Explorer, InfoKind, Item, Kind, Listed, Saved, Shown, Timed};
use umodo_sdk::kit::{Period, Scale, at_day, day_of, day_start, ms_of_day, read};
use umodo_sdk::parts::kit::{Added, Quick};
use umodo_sdk::parts::{Btn, Choice, Drop, Month, Pop, row};
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::{Response, Ui};
use umodo_sdk::{Args, Area, Command, Context, Cx, Division, Edge, Manifest, Meanwhile, Panel, Run, Section, SetBy, Setting, While};

/// The saved searches, and how much time they show.
pub const SEEKS: [(&str, Scale); 5] = [("Day", Scale::Day), ("Week", Scale::Week), ("Month", Scale::Month), ("Agenda", Scale::Day), ("Year", Scale::Year)];

/// An event that isn't there yet.
#[derive(Clone, Debug)]
pub struct Draft {
    pub area: Area,
    pub form: Form,
}

/// What shows the events of an area, and which id each of them has in it: for what opens beside one.
pub struct Near {
    pub shown: Response,
    pub ids: HashMap<String, u64>,
}

pub struct Sight {
    /// The hours in sight, in microseconds since midnight.
    pub view: (f64, f64),
    /// What is selected.
    pub chosen: Option<String>,
    /// Days that were dragged over in the small month.
    pub range: Option<(Date, Date)>,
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
    pub short: Option<String>,
    pub ask: Option<(Occ, Change, Area)>,
    pub open_form: Option<Open>,
    pub menu: Option<Occ>,
    pub over: &'static str,
    pub recorded: bool,
    /// How long a new event is, and whether weeks have their numbers at the left.
    pub long: i64,
    pub numbers: bool,
    pub small: Option<(Date, Date)>,
    pub naming: Option<Naming>,
    pub leaving: Option<(String, String)>,
    pub task_find: String,
    /// A date is asked for, and which month is in sight there.
    going: Option<(Area, Date)>,
    /// The core has said that reminders are due since this moment.
    due: Option<i64>,
}

pub fn app() -> Box<dyn App> {
    Box::new(Calendar {
        plan: Plan::default(),
        ex: Timed::new(&["explore"], SEEKS.to_vec(), seeks(), list, |_, l| {
            let mut e = Explorer::new(l).nothing("Nothing is planned", "Choose another day above, or add an event.").with_own("day", "Day", "calendar").with_own("week", "Week", "calendar-range").with_own("month", "Month", "calendar-days");
            e.lacks = ["cut", "copy", "paste", "beside"].map(String::from).to_vec();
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
        long: 30 * MINUTE,
        numbers: true,
        small: None,
        naming: None,
        leaving: None,
        task_find: String::new(),
        going: None,
        due: None,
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

/// What there is in a period, as results.
fn items(plan: &mut Plan, cx: &Cx, p: Period, seek: Option<&str>) -> Vec<Item> {
    let now = cx.now();
    let (a, b) = if seek == Some("Agenda") { (day_start(p.day, &now), day_start(add_days(p.day, 60), &now)) } else { p.span(&now) };
    let l = plan.between(cx, a, b);
    l.iter()
        .map(|o| {
            let icon = if !o.icon.is_empty() { o.icon.as_str() } else { ["calendar", "check", "dumbbell", "utensils"][o.of as usize] };
            let rep = plan.items.get(&o.id).and_then(|t| repeat::Repeat::read(t.whole("repeats"))).map(|r| r.say()).unwrap_or_default();
            let tags = plan.items.get(&o.id).map(|t| t.list("tag")).unwrap_or_default();
            let cal = match o.of { Of::Event => plan.items.get(&o.calendar).map_or("", |c| c.title()), of => Of::OTHERS.iter().find(|x| x.0 == of).map_or("", |x| x.1) };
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

impl Calendar {
    /// What is typed above, without what is a time in it.
    pub fn find(&self, area: Area) -> String {
        self.sights.get(&area).map_or(String::new(), |s| s.quick.text.trim().to_lowercase()).split_whitespace().take(3).collect::<Vec<_>>().join(" ")
    }

    pub fn choose(&mut self, area: Area, key: &str) {
        if let Some(s) = self.sights.get_mut(&area) {
            s.chosen = Some(key.into());
        }
        self.ex.ex.pick(area, key);
    }

    fn chosen(&mut self, cx: &Cx, area: Area) -> Option<Occ> {
        let k = self.sights.get(&area)?.chosen.clone()?;
        self.plan.find(cx, &k)
    }

    /// Adds what was typed, "Dentist Friday 15:00".
    fn add_text(&mut self, cx: &mut Cx, area: Area, text: &str) {
        let now = cx.now();
        let r = read(text, &now, &[]);
        let day = r.day.or(self.ex.period(area).map(|p| p.day)).unwrap_or(day_of(now.at, &now));
        let mut f = Form { title: if r.title.is_empty() { "New event".into() } else { r.title.clone() }, calendar: self.plan.usual_calendar(), tags: r.tags.clone(), ..Default::default() };
        match r.from {
            Some(ms) => {
                f.start = at_day(day, ms, &now);
                f.end = match (r.to, r.long) {
                    (Some(t), _) if t > ms => at_day(day, t, &now),
                    (_, Some(l)) => f.start + l * 1000,
                    _ => f.start + self.long,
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
                self.ex.set_period(area, Period::new(p.scale, day));
            }
        }
    }

    fn top(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let mut new = false;
        let mut added = None;
        let Some(s) = self.sights.get_mut(&area) else { return };
        row(ui, |ui| {
            new = ui.add(Btn::new("New event").icon("plus").main().hot("N").tip("At the next free hour of the selected day")).clicked();
            let words = read(&s.quick.text, &now, &[]).words(&now);
            added = s.quick.show(ui, "calendar", "Dentist Friday 15:00", &words, &[]);
        });
        if new {
            self.command(cx, area, "new");
        }
        if let Some(Added::Text(t)) = added {
            self.add_text(cx, area, &t);
        }
    }

    fn strip(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let seek = self.ex.ex.shown(area);
        let Some(p) = self.ex.period(area) else { return };
        let (a, b) = p.days();
        let l = self.plan.between(cx, day_start(add_days(a, -45), &now), day_start(add_days(b, 45), &now));
        let full: HashSet<Date> = l.iter().map(|o| day_of(o.start, &now)).collect();
        let mut to = None;
        self.ex.strip(ui, area, &[p.scale], &now, &|d| full.contains(&d), |ui| {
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
        if self.ex.period(area) != Some(p) && let Some(s) = self.sights.get_mut(&area) {
            s.range = None;
        }
        if let Some(t) = to {
            self.show(area, t, None);
        }
        // Go to a date.
        if let Some((_, mut month)) = self.going.take_if(|g| g.0 == area) {
            let first = monday(month.first_of_month());
            let l = self.plan.between(cx, day_start(first, &now), day_start(add_days(first, 42), &now));
            let r = Pop::quick("go-to").show(ui.ctx(), |ui| Month::new(&mut month, day_of(now.at, &now)).small().chosen(p.day, p.day).marked(l.iter().map(|o| day_of(o.start, &now))).show(ui));
            match r.inner {
                Some((d, _)) => self.ex.set_period(area, Period::new(p.scale, d)),
                None if r.ended.is_none() => self.going = Some((area, month)),
                None => (),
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
            self.ex.set_period(area, Period::new(p.scale, d));
        }
        // Its hours come into sight.
        if let (None, Some(s)) = (o.days, self.sights.get_mut(&area)) {
            let x = ms_of_day(o.start, &now) as f64 * 1000.0;
            let long = s.view.1 - s.view.0;
            if x < s.view.0 || x + (HOUR / 2) as f64 > s.view.1 {
                let from = (x - long / 3.0).clamp(0.0, DAY as f64 - long);
                s.view = (from, from + long);
            }
        }
        self.choose(area, &o.key());
    }

    /// False: it isn't one of the Calendar's own.
    fn command(&mut self, cx: &mut Cx, area: Area, name: &str) -> bool {
        let now = cx.now();
        let Some(p) = self.ex.period(area) else { return false };
        if let Some(s) = SEEKS.iter().find(|s| format!("show-{}", s.0.to_lowercase()) == name) {
            self.show(area, s.0, None);
            return true;
        }
        let go = |c: &mut Calendar, d: Date| {
            if let Some(s) = c.sights.get_mut(&area) {
                s.range = None;
            }
            c.ex.set_period(area, Period::new(p.scale, d));
        };
        match name {
            "today" => go(self, day_of(now.at, &now)),
            "period-next" | "period-previous" => {
                let mut q = p;
                q.step(if name == "period-next" { 1 } else { -1 });
                go(self, q.day);
            }
            "day-next" => go(self, add_days(p.day, 1)),
            "day-previous" => go(self, add_days(p.day, -1)),
            "go-to" => self.going = Some((area, p.day.first_of_month())),
            "event-next" => self.walk(cx, area, 1),
            "event-previous" => self.walk(cx, area, -1),
            "new" => {
                let a = self.free_hour(p.day, cx);
                self.draft = Some(Draft::new(area, a, a + self.long, &self.plan));
            }
            "quick" => if let Some(s) = self.sights.get_mut(&area) { s.quick.focus = true },
            "delete" => if let Some(o) = self.chosen(cx, area) { self.change(cx, area, &o, Change::Gone) },
            "shows" => {
                if let Some(o) = self.chosen(cx, area).filter(|o| o.of == Of::Event) {
                    let n = (o.shows as usize + 1) % 3;
                    self.change(cx, area, &o, Change::Infos(obj(json!({"shows": if n == 0 { Value::Null } else { json!(Shows::ALL[n].1.to_lowercase()) }}))));
                }
            }
            "edit" => if let Some(k) = self.sights.get(&area).and_then(|s| s.chosen.clone()) { self.short = Some(k) },
            "move-up" | "move-down" | "move-left" | "move-right" | "longer" | "shorter" => {
                let Some(o) = self.chosen(cx, area) else { return true };
                let q = 15 * MINUTE;
                let days = |n: i64| {
                    let f = |t: i64| at_day(add_days(day_of(t, &now), n), ms_of_day(t, &now), &now);
                    Change::Time(f(o.start), f(o.start) + o.long())
                };
                let c = match (name, o.days) {
                    ("move-left", Some((a, b))) => Change::Days(add_days(a, -1), add_days(b, -1)),
                    ("move-right", Some((a, b))) => Change::Days(add_days(a, 1), add_days(b, 1)),
                    ("longer", Some((a, b))) => Change::Days(a, add_days(b, 1)),
                    ("shorter", Some((a, b))) => Change::Days(a, add_days(b, -1).max(a)),
                    (_, Some(_)) => return true,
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
            _ => return false,
        }
        true
    }
}

impl App for Calendar {
    fn manifest(&self) -> Manifest {
        let sections = vec![
            Section::new("add", "New event", "plus", "Adds events, and finds those in sight").bare(),
            Section::new("period", "Period", "calendar-days", "Which days are in sight").bare(),
            Section::new("small-month", "Month", "calendar", "A small month, to go to other days"),
            Section::new("calendars", "Calendars", "calendars", "Which calendars are shown"),
            Section::new("event", "Event Editor", "pencil", "Everything about the selected event").fills(),
            Section::new("to-plan", "To Plan", "list-checks", "Tasks that have no time yet").fills(),
        ];
        let mut explore = umodo_sdk::explore::area("explore", "Explore", "calendar", "Events by day, week, month or year", &[], &["event", "to-plan"]).up().lacks(&["item-new", "item-delete", "item-copy", "item-cut", "item-paste", "item-path", "item-toggle", "rate-"]);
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
            // T is today here.
            c("item-tags", "Tags", "tag", &["Alt+T"]),
        ]);
        own.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"));
        let contexts = vec![
            Context::new("calendar:over/event", "Over an event", "The pointer is over an event. Also: end, free-time, day, all-day"),
            Context::new("calendar:now", "An event takes place", "Its value is the event's title"),
            Context::new("calendar:soon", "An event starts soon", "Within a quarter of an hour. Its value is the event's title"),
            Context::new("calendar:busy", "You are busy", "An event takes place that shows you as busy"),
        ];
        Manifest {
            areas: vec![explore],
            sections,
            commands: own,
            contexts,
            settings: vec![
                Setting::new("Events", "length", "Length of a new event", "How long an event is that is made with one click", SetBy::Number { min: 5.0, max: 480.0, step: 5.0, unit: "min".into() }, json!(30)),
                Setting::new("Month", "weeks", "Numbers of the weeks", "At the left of each week", SetBy::Switch, json!(true)),
            ],
            tips: vec!["Drag over free time to make an event.".into(), "With an event selected, drag with Shift over free time to give it more, also after a gap. With Alt you take time away.".into(), "Hold Alt and turn the wheel to make the hours taller.".into()],
            ..Manifest::new("calendar", "Calendar", "calendar-days", 160.0, "Events, and whatever else has a time in other apps")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        self.event(cx, "settings", &Value::Null);
    }

    /// Reminders, once the core has said that it is time, and what they are about is there.
    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        self.plan.items.keep(cx);
        if self.plan.items.waits.is_none()
            && let Some(from) = self.due.take()
        {
            let now = cx.now();
            let mut l = self.reminders(cx, from - 1, now.at);
            // They can come late: then what is long over doesn't matter any more, and of several for an event the last one is enough.
            let mut seen = HashSet::new();
            l.reverse();
            l.retain(|r| r.2.end > now.at - DAY && seen.insert(r.2.key()));
            for (at, m, o) in l.iter().rev() {
                let left = o.start - now.at;
                let text = match m {
                    0 if now.at - at < MINUTE => "now".into(),
                    m if now.at - at < MINUTE => format!("in {}", editor::say_before(*m).trim_end_matches(" before")),
                    _ if left >= MINUTE => format!("in {}", duration(left as f64)),
                    _ => format!("{}, {}", say(day_of(o.start, &now), day_of(now.at, &now)), self.say_time(o, &now)),
                };
                cx.remind("bell", &o.title, &text);
            }
        }
        None
    }

    /// For the next days the core knows by itself when what goes on, and when the next reminder is due.
    fn meanwhile(&mut self, cx: &mut Cx) -> Option<Meanwhile> {
        if self.plan.items.waits.is_some() || self.due.is_some() {
            return None;
        }
        let now = cx.now();
        let today = day_of(now.at, &now);
        let (from, to) = (day_start(today, &now), day_start(add_days(today, 8), &now));
        let mut holds = vec![];
        for o in self.plan.between(cx, from, to).iter().filter(|o| o.days.is_none()) {
            for (a, b) in o.pieces() {
                holds.push(While::new(format!("calendar:now/{}", o.title), a, b));
                if o.shows == Shows::Busy {
                    holds.push(While::new("calendar:busy", a, b));
                }
            }
            holds.push(While::new(format!("calendar:soon/{}", o.title), o.start - 15 * MINUTE, o.start));
        }
        // All of this is made anew while a day of it is left.
        let at = self.reminders(cx, now.at, to).first().map_or(i64::MAX, |r| r.0).min(to - DAY);
        Some(Meanwhile { at: Some(at), holds, things: self.plan.items.kinds(), tracks: vec!["food.meal".into()], ..Default::default() })
    }

    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        self.plan.past.event(name, with);
        self.plan.items.event(name);
        if name == "due" {
            self.due = with["at"].as_i64();
        }
        if name == "settings"
            && let Ok(v) = cx.call("settings", Value::Null)
        {
            let hidden: Vec<String> = v["hidden"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            if hidden != self.plan.hidden {
                self.plan.hidden = hidden;
                self.plan.hide("", false);
            }
            self.recorded = v["recorded"].as_bool().unwrap_or(false);
            self.long = v["length"].as_f64().map_or(30, |m| m as i64).max(5) * MINUTE;
            self.numbers = v["weeks"].as_bool().unwrap_or(true);
        }
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        let now = cx.now();
        self.plan.items.keep(cx);
        self.ex.open(cx, a, kind, state, day_of(now.at, &now));
        let v = |n: usize| state["hours"][n].as_f64().map(|h| h * HOUR as f64);
        self.sights.insert(a, Sight { view: v(0).zip(v(1)).unwrap_or((7.0 * HOUR as f64, 21.0 * HOUR as f64)), chosen: state["event"].as_str().map(String::from), range: None, quick: Quick::default(), fresh: state.get("seek").is_none() });
        if state.get("seek").is_none() {
            let s = state["show"].as_str().unwrap_or("Week").to_string();
            self.show(a, &s, state["day"].as_str().and_then(|d| d.parse().ok()));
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
        let a = v.area;
        if v.is_main() && self.sights.get_mut(&a).is_some_and(|s| std::mem::take(&mut s.fresh)) && ui.available_width() < 420.0 {
            self.show(a, "Agenda", None);
        }
        let seek = self.ex.ex.shown(a);
        let mark = self.plan.mark() ^ days::hash(&seek);
        let plan = &mut self.plan;
        self.ex.fill(a, mark, |p| Some(items(plan, cx, p, seek.as_deref())));
        match v.section() {
            "add" => v.first_row(ui, |ui| self.top(ui, cx, a)),
            "period" => self.strip(ui, cx, a),
            "small-month" => self.small_month(ui, cx, a),
            "calendars" => self.calendars_panel(ui, cx, a),
            "event" => self.event_editor(ui, cx, a),
            "to-plan" => self.to_plan(ui, cx, a),
            _ => {
                // Results are the core's matter. Days and weeks are shown by this app.
                let near = if self.ex.ex.view(ui, v) {
                    None
                } else if self.ex.ex.own(a).as_deref() == Some("month") {
                    self.month_main(ui, cx, a)
                } else {
                    self.days_main(ui, cx, a)
                };
                if v.is_main() {
                    // The line that says when it is goes on.
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
                    self.short_editor(ui, cx, a, near);
                    self.ask_which(ui, cx);
                    self.side_pops(ui, cx);
                }
            }
        }
        for (area, d) in self.ex.ex.did() {
            self.explored(cx, area, d);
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
        // Among results, the next event is the one below.
        let other = match r.command.as_str() { "event-previous" => "item-up", "event-next" => "item-down", _ => "" };
        if !other.is_empty() && self.ex.ex.own(a).is_none() {
            self.ex.ex.run(&Run { command: other.into(), args: Args(Value::Null), area: Some(a) });
            return true;
        }
        self.command(cx, a, &r.command)
    }
}

impl Calendar {
    /// Carries out what somebody did among the results.
    fn explored(&mut self, cx: &mut Cx, area: Area, d: Did) {
        match d {
            Did::Open(i, _) => if let Some((_, at)) = plan::read_key(&i.id) {
                self.choose(area, &i.id);
                self.show(area, "Day", Some(day_of(at, &cx.now())));
            },
            Did::Picked => {
                let id = self.ex.ex.active(Some(area)).map(|i| i.id);
                if let (Some(s), Some(id)) = (self.sights.get_mut(&area), id) {
                    s.chosen = Some(id);
                }
            }
            Did::Act(what, l) => for i in &l {
                let Some(o) = self.plan.find(cx, &i.id) else { continue };
                match what.as_str() {
                    "delete" => self.change(cx, area, &o, Change::Gone),
                    "duplicate" if o.of == Of::Event => self.duplicate(cx, area, &o),
                    _ => (),
                }
            },
            Did::Set(l, info, v) => for id in &l {
                let Some(o) = self.plan.find(cx, id).filter(|o| o.of == Of::Event) else { continue };
                if ["title", "place", "people", "tag"].contains(&info.as_str()) {
                    self.change(cx, area, &o, Change::Infos(obj(json!({ info.as_str(): v }))));
                }
            },
            _ => (),
        }
    }
}
