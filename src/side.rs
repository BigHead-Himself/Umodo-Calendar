//! Which calendars there are, and what is still to be planned.

use crate::Calendar;
use crate::plan::{Of, obj};
use serde_json::{Value, json};
use umodo_sdk::color::theme;
use umodo_sdk::parts::{Btn, Field, Pop, eye, hues, nest, pop, row, show, toggle};
use umodo_sdk::ui::{Carry, Ui};
use umodo_sdk::{Area, Cx, Load};

/// What is being added or renamed.
#[derive(Default)]
pub struct Naming {
    pub id: Option<String>,
    pub title: String,
    pub hue: f32,
    /// The path of an iCalendar file instead.
    pub file: Option<String>,
    pub account: bool,
}

impl Calendar {
    pub fn calendars_panel(&mut self, ui: &mut Ui, cx: &mut Cx, _: Area) {
        let l: Vec<(String, String, String, f32)> = self.plan.calendars().iter().map(|c| (c.id.clone(), c.title().into(), c.text("from").into(), c.number("hue").unwrap_or(205.0) as f32)).collect();
        let mut from: Vec<String> = l.iter().map(|c| c.2.clone()).collect();
        from.sort();
        from.dedup();
        if from.is_empty() {
            from.push(String::new());
        }
        let mut turn: Option<(String, bool)> = None;
        let mut only: Option<String> = None;
        let mut entry = |ui: &mut Ui, id: &str, title: &str, icon: &str, hue: f32, hidden: bool, menu: &mut dyn FnMut(&mut Ui)| {
            let c = theme().hue(hue);
            let line = if icon.is_empty() { show::line(title).dot(c) } else { show::line(title).icon(icon).ink(c) };
            let mut on = !hidden;
            let r = ui.push_id(id, |ui| line.dim(hidden).show_with(ui, |ui| eye(ui, &mut on, if hidden { "Show it" } else { "Hide it" }).clicked())).inner;
            if r.inner || r.response.clicked() {
                turn = Some((id.to_string(), !hidden));
            }
            pop::context_menu(&r.response, |ui| {
                if pop::menu_item(ui, "eye", "Show only this one", "").clicked() {
                    only = Some(id.to_string());
                }
                menu(ui);
            });
        };
        let mut edit = None;
        let mut gone = None;
        for f in &from {
            nest(if f.is_empty() { "monitor" } else { "cloud" }, if f.is_empty() { "This computer" } else { f }).id(("account", f)).show(ui, |ui| {
                for (id, title, _, hue) in l.iter().filter(|c| c.2 == *f) {
                    let hidden = self.plan.hidden.contains(id);
                    entry(ui, id, title, "", *hue, hidden, &mut |ui| {
                        if pop::menu_item(ui, "pencil", "Name and color", "").clicked() {
                            edit = Some(Naming { id: Some(id.clone()), title: title.clone(), hue: *hue, ..Default::default() });
                        }
                        if pop::menu_danger(ui, "trash-2", "Delete it with all of its events", "").clicked() {
                            gone = Some((id.clone(), title.clone()));
                        }
                    });
                }
            });
        }
        nest("layout-grid", "Other apps").id("others").tip("What has a time there. It stays theirs, so moving it here changes it there").show(ui, |ui| {
            for (n, (_, name, icon)) in Of::OTHERS.iter().enumerate() {
                let hidden = self.plan.hidden.iter().any(|h| h == name);
                entry(ui, name, name, icon, [50.0, 5.0, 95.0][n], hidden, &mut |_| {});
            }
        });
        if let Some((id, hide)) = turn {
            self.plan.hide(&id, hide);
            self.keep_hidden(cx);
        }
        if let Some(id) = only {
            self.plan.hidden = l.iter().map(|c| c.0.clone()).chain(Of::OTHERS.iter().map(|o| o.1.to_string())).filter(|x| *x != id).collect();
            self.plan.hide("", false);
            self.keep_hidden(cx);
        }
        if let Some(e) = edit {
            self.naming = Some(e);
        }
        if let Some((id, title)) = gone {
            self.leaving = Some((id, title));
        }
        ui.add_space(4.0);
        if toggle::switch(ui, &mut self.recorded, "What Tracker recorded").tip("A narrow lane beside each day: what was in front at that time").changed() {
            let _ = cx.call("set", json!({"name": "recorded", "value": self.recorded}));
        }
        ui.add_space(4.0);
        let r = ui.add(Btn::new("Add").icon("plus").arrow().tip("A calendar, an account or a file"));
        pop::menu(&r, |ui| {
            if pop::menu_item(ui, "calendar-plus", "New calendar", "").clicked() {
                self.naming = Some(Naming { hue: (l.len() as f32 * 67.0 + 140.0) % 360.0, ..Default::default() });
            }
            if pop::menu_item(ui, "cloud", "Connect an account…", "").clicked() {
                self.naming = Some(Naming { account: true, ..Default::default() });
            }
            if pop::menu_item(ui, "file-input", "Open an iCalendar file…", "").clicked() {
                self.naming = Some(Naming { file: Some(String::new()), ..Default::default() });
            }
        });
    }

    pub fn keep_hidden(&self, cx: &mut Cx) {
        let _ = cx.call("set", json!({"name": "hidden", "value": self.plan.hidden}));
    }

    pub fn side_pops(&mut self, ui: &mut Ui, cx: &mut Cx) {
        if let Some((id, title)) = self.leaving.clone() {
            let events: Vec<String> = self.plan.items.of("event").filter(|e| e.text("calendar") == id).map(|e| e.id.clone()).collect();
            match pop::confirm(ui.ctx(), "calendar-gone", &format!("Delete \"{title}\"?"), &format!("Its {} events go with it. Ctrl+Z brings them back.", events.len()), "Delete") {
                Some(true) => {
                    let mut all = events;
                    all.push(id);
                    self.plan.items.remove(cx, &all, &format!("\"{title}\""));
                    self.leaving = None;
                }
                Some(false) => self.leaving = None,
                None => {}
            }
        }
        let Some(mut n) = self.naming.take() else { return };
        let (icon, title, ok) = if n.account { ("cloud", "Connect an account", None) } else if n.file.is_some() { ("file-input", "Open an iCalendar file", Some("Open")) } else if n.id.is_some() { ("pencil", "Calendar", Some("Done")) } else { ("calendar-plus", "New calendar", Some("Add")) };
        let can = n.file.as_ref().map_or(!n.title.trim().is_empty(), |f| !f.trim().is_empty());
        let p = Pop::long("naming", icon, title).wide(300.0).confirm(ok).can(can).show(ui.ctx(), |ui| {
            if n.account {
                ui.md("Google, Microsoft and CalDAV accounts are connected through Umodo's website, which isn't there yet. Until then, export a calendar there as an iCalendar file (`.ics`) and open it here.");
                return false;
            }
            if let Some(f) = &mut n.file {
                let r = Field::new(f).icon("file").faint("Path of an .ics file").wide(ui.available_width()).first().tip("It can be dropped here too").show(ui);
                if let Some(p) = r.takes(&["files"]).and_then(|l| l.items.into_iter().next()) {
                    *f = p;
                }
                ui.faint("Its events go into a calendar of their own.");
                return r.entered;
            }
            let e = Field::new(&mut n.title).faint("Name").wide(ui.available_width()).first().show(ui).entered;
            row(ui, |ui| {
                ui.faint("Color");
                hues(ui, &mut n.hue);
            });
            e
        });
        let done = matches!(p.ended, Some(pop::Ended::Done)) || p.inner && can;
        if done {
            if let Some(f) = &n.file {
                self.open_ics(cx, f.trim().trim_matches('"'));
            } else {
                let m = obj(json!({"title": n.title.trim(), "hue": n.hue}));
                match &n.id {
                    Some(id) => self.plan.items.put(cx, id, m, "It is as before"),
                    None => { self.plan.items.make(cx, "calendar", m, "The calendar is gone"); }
                }
            }
        } else if p.ended.is_none() {
            self.naming = Some(n);
        }
    }

    pub fn open_ics(&mut self, cx: &mut Cx, path: &str) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => return cx.toast("circle-alert", format!("It can't be read: {e}")),
        };
        let (name, l) = crate::ics::read(&text, &cx.now());
        if l.is_empty() {
            return cx.toast("circle-alert", "There are no events in it");
        }
        let name = name.unwrap_or_else(|| std::path::Path::new(path).file_stem().map_or("Calendar".into(), |s| s.to_string_lossy().into_owned()));
        let n = l.len();
        let hue = (self.plan.calendars().len() as f32 * 67.0 + 140.0) % 360.0;
        let Some(c) = self.plan.items.make(cx, "calendar", obj(json!({"title": name, "hue": hue})), "") else { return };
        let l = l.into_iter().map(|mut m| { m.insert("calendar".into(), json!(c)); ("event".to_string(), m) }).collect();
        self.plan.items.make_all(cx, l, "They are gone again");
        cx.toast("calendar-check", format!("{n} events from \"{name}\""));
    }

    /// Tasks that have no time yet.
    pub fn to_plan(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        Field::new(&mut self.task_find).icon("search").faint("Search").clear().wide(ui.available_width()).show(ui);
        let f = self.task_find.trim().to_lowercase();
        let l: Vec<(String, String, String, f32, f64)> = self.plan.items.of("task").filter(|x| x.text("start").is_empty() && !x.flag("done") && (f.is_empty() || x.title().to_lowercase().contains(&f) || x.text("project").to_lowercase().contains(&f))).map(|x| {
            let p = self.plan.items.named("project", x.text("project"));
            (x.id.clone(), x.title().to_string(), p.map_or("check".to_string(), |p| p.text("icon").to_string()), p.and_then(|p| p.number("hue")).unwrap_or(50.0) as f32, x.number("hours").unwrap_or(0.0))
        }).collect();
        if l.is_empty() {
            show::nothing(ui, "list-checks", "Everything has its time", "Tasks without a time show here.");
            return;
        }
        ui.faint("Drag one into the calendar to give it a time.");
        for (id, title, icon, hue, hours) in l {
            let line = show::line(&title).icon(&icon).ink(theme().hue(hue)).card().drag();
            let line = if hours > 0.0 { line.right(format!("{hours} h")) } else { line };
            let resp = ui.push_id(&id, |ui| line.show(ui)).inner;
            cx.drag(&resp, || Load { kind: "task".into(), icon, text: title, items: vec![id.clone()], with: Value::Null });
            let resp = resp.on_hover_cursor("grab").tip("Two clicks give it the next free hour of the selected day");
            if resp.double_clicked() {
                let d = self.ex.period(area).map(|p| p.day).unwrap_or_default();
                let a = self.free_hour(d, cx);
                let long = if hours > 0.0 { (hours * 3600e6) as i64 } else { self.long_day(cx) };
                self.plan_task(cx, std::slice::from_ref(&id), a, long);
                self.choose(area, &format!("{id}@{a}"));
            }
        }
    }
}
