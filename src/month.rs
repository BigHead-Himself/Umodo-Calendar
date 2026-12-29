//! A month as a table of weeks that goes on without a break, and the small one at the side.

use crate::plan::{Change, Occ};
use crate::{Calendar, Draft};
use egui::{Align2, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use metalcore::draw::{line, put};
use metalcore::widgets::graph::{WEEKDAYS, hour};
use metalcore::widgets::time::{MONTHS, add_days, add_months, days_between, monday, say};
use metalcore::{Metal, Tips, icons, pop, theme::mix};
use trakore::{DAY, HOUR};
use umodo_kit::{day_of, day_start, wall};
use umodo_sdk::{Area, Cx};

impl Calendar {
    pub fn month_main(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let t = self.theme.clone();
        let Some(mut p) = self.ex.period(area) else { return };
        let weeks = cx.call("setting", serde_json::json!({"name": "weeks"})).ok().and_then(|v| v.as_bool()).unwrap_or(true);
        let find = self.find(area);
        let (all, back) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        let tight = all.width() < 480.0;
        // On a small screen, the events of the selected day are listed below.
        let list = if tight { (all.height() * 0.38).max(150.0) } else { 0.0 };
        let all = Rect::from_min_max(all.min, pos2(all.max.x, all.max.y - list));
        let nums = if weeks && !tight { 26.0 } else { 0.0 };
        let row = t.row();
        let grid = Rect::from_min_max(pos2(all.min.x + nums, all.min.y + row), all.max);
        let col = grid.width() / 7.0;
        let high = (grid.height() / 6.0).max(if tight { 34.0 } else { 74.0 });
        let first = p.day.first_of_month();

        let Some(s) = self.sights.get_mut(&area) else { return };
        if s.month != Some(first) {
            // It was chosen somewhere else.
            s.month = Some(first);
            s.scroll = 0.0;
        }
        if ui.rect_contains_pointer(grid) {
            s.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        // The month in the middle is the one in sight.
        let mid = add_days(monday(first), 7 * ((s.scroll + grid.height() * 0.42) / high).floor() as i64 + 3);
        if (mid.year(), mid.month()) != (first.year(), first.month()) && s.scroll != 0.0 {
            let new = mid.first_of_month();
            s.scroll -= days_between(monday(first), monday(new)) as f32 / 7.0 * high;
            s.month = Some(new);
            p.day = new;
            self.ex.set_period(cx, area, p);
        }
        let Some(s) = self.sights.get(&area) else { return };
        let first = p.day.first_of_month();
        let scroll = s.scroll;
        let chosen = s.chosen.clone();
        let painter = ui.painter().with_clip_rect(all);
        for n in 0..7 {
            let x = grid.min.x + n as f32 * col;
            painter.text(pos2(x + col / 2.0, all.min.y + row / 2.0), Align2::CENTER_CENTER, if col < 60.0 { WEEKDAYS[n][..1].to_string() } else { WEEKDAYS[n].to_string() }, t.small(), t.c.text_2);
        }
        let clip = ui.painter().with_clip_rect(grid.expand2(vec2(nums, 0.0)));
        let start = (scroll / high).floor() as i64;
        let count = (grid.height() / high).ceil() as i64 + 1;
        let line_h = (t.size.small * 1.55).round();
        let mut act: Option<(String, bool, Rect)> = None;
        let mut moved: Option<(Occ, Change)> = None;
        let mut go = None;
        let mut select = None;
        let mut double = None;
        let day_at = |q: egui::Pos2| grid.contains(q).then(|| add_days(monday(first), 7 * ((q.y - grid.min.y + scroll) / high).floor() as i64 + (((q.x - grid.min.x) / col).floor() as i64).clamp(0, 6)));
        let mouse = ui.ctx().pointer_latest_pos();
        let mut over = "";
        for w in start..start + count {
            let monday = add_days(monday(first), w * 7);
            let y = grid.min.y + w as f32 * high - scroll;
            clip.line_segment([pos2(all.min.x, y), pos2(all.max.x, y)], Stroke::new(1.0, t.c.border));
            if nums > 0.0 {
                clip.text(pos2(all.min.x + nums / 2.0, y + line_h * 0.7), Align2::CENTER_CENTER, monday.iso_week_date().week().to_string(), t.small(), t.c.muted);
            }
            let l = self.plan.between(cx, day_start(monday, &now), day_start(add_days(monday, 7), &now));
            // What takes whole days has a row of its own through the week, and the rest fills up what is free below.
            let whole = crate::days::stacked(l.iter(), monday, 7);
            let fit = if tight { 0 } else { ((high - line_h * 1.25) / (line_h + 1.0)).floor().max(1.0) as usize };
            for n in 0..7usize {
                let d = add_days(monday, n as i64);
                let cell = Rect::from_min_size(pos2(grid.min.x + n as f32 * col, y), vec2(col, high));
                let seen = cell.intersect(grid);
                if seen.height() < 1.0 {
                    continue;
                }
                let mut rows: Vec<Option<(&Occ, bool, bool)>> = vec![];
                for (k, a, b, o) in &whole {
                    if (*a..=*b).contains(&n) {
                        if rows.len() <= *k {
                            rows.resize(*k + 1, None);
                        }
                        rows[*k] = Some((o, *a == n, *b == n));
                    }
                }
                let (x0, x1) = (day_start(d, &now), day_start(add_days(d, 1), &now));
                for o in l.iter().filter(|o| o.days.is_none() && o.start < x1 && o.end > x0) {
                    let e = Some((o, o.start >= x0, o.end <= x1));
                    match rows.iter_mut().find(|r| r.is_none()) { Some(r) => *r = e, None => rows.push(e) }
                }
                let many = rows.iter().flatten().count();
                let own = (d.year(), d.month()) == (first.year(), first.month());
                let is_chosen = d == p.day && tight;
                if !own {
                    clip.rect_filled(cell, 0.0, t.c.panel.gamma_multiply(0.6));
                }
                if n > 0 {
                    clip.line_segment([cell.left_top(), cell.left_bottom()], Stroke::new(1.0, t.c.border));
                }
                let resp = ui.interact(seen, ui.scope_id().with(("cell", d.to_string())), Sense::click());
                if resp.hovered() {
                    over = "day";
                }
                if resp.clicked() {
                    select = Some(d);
                }
                if resp.double_clicked() {
                    double = Some((d, cell.right_top()));
                }
                let name = if d.day() == 1 { format!("{} {}", &MONTHS[d.month() as usize - 1][..3], d.day()) } else { d.day().to_string() };
                let at = pos2(cell.min.x + 14.0, cell.min.y + line_h * 0.7);
                if d == today {
                    clip.circle_filled(at, line_h * 0.62, t.c.accent);
                }
                if is_chosen {
                    clip.rect_stroke(cell.shrink(1.0), t.round_small(), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
                }
                let nr = Rect::from_min_size(cell.min + vec2(2.0, 1.0), vec2(if d.day() == 1 { 40.0 } else { 26.0 }, line_h * 1.25)).intersect(grid);
                let r = ui.interact(nr, ui.scope_id().with(("nr", d.to_string())), Sense::click());
                clip.text(if d.day() == 1 { pos2(at.x + 6.0, at.y) } else { at }, Align2::CENTER_CENTER, name, if d == today { t.strong_small() } else { t.small() }, if d == today { t.c.on_accent } else if r.hovered() { t.c.text_strong } else if own { t.c.text } else { t.c.muted });
                if r.on_hover_cursor(CursorIcon::PointingHand).tip("Show this day").clicked() && !tight {
                    go = Some(d);
                }
                if tight {
                    let k = many.min(4);
                    for (j, (o, ..)) in rows.iter().flatten().take(k).enumerate() {
                        clip.circle_filled(pos2(cell.center().x + (j as f32 - (k as f32 - 1.0) / 2.0) * 7.0, cell.max.y - 8.0), 2.4, t.hue(o.hue));
                    }
                    continue;
                }
                let room = if rows.len() > fit { fit - 1 } else { rows.len() };
                for (k, r) in rows.iter().enumerate().take(room) {
                    let Some((o, begins, ends)) = r else { continue };
                    let y = cell.min.y + line_h * 1.3 + k as f32 * (line_h + 1.0);
                    let q = Rect::from_min_max(pos2(cell.min.x + if *begins { 2.0 } else { 0.0 }, y), pos2(cell.max.x - if *ends { 3.0 } else { 0.0 }, y + line_h));
                    if !grid.intersects(q) {
                        continue;
                    }
                    let resp = ui.interact(q.intersect(grid), ui.scope_id().with(("occ", o.key(), n)), Sense::click_and_drag());
                    let lit = chosen.as_deref() == Some(&o.key());
                    let dim = !find.is_empty() && !o.title.to_lowercase().contains(&find);
                    if resp.hovered() {
                        over = "event";
                    }
                    let mut u = ui.new_child(egui::UiBuilder::new().max_rect(q).id_salt(("bar", n, k)));
                    u.set_clip_rect(grid);
                    if o.days.is_some() {
                        if *begins || n == 0 {
                            // One bar for all of its days in this week.
                            let last = whole.iter().find(|w| w.3.key() == o.key()).map_or(n, |w| w.2);
                            self.bar(&u, Rect::from_min_max(q.min, pos2(grid.min.x + (last + 1) as f32 * col - 3.0, q.max.y)), o, &find, lit, resp.hovered());
                        }
                    } else {
                        if lit || resp.hovered() {
                            clip.rect_filled(q, t.round_small(), if lit { t.c.raised_2 } else { t.c.row_hover });
                        }
                        let ink = if dim || !own { t.c.muted } else { t.c.text };
                        let c = t.hue(o.hue);
                        if o.shows == crate::plan::Shows::Tentative { clip.circle_stroke(pos2(q.min.x + 6.0, q.center().y), 3.0, Stroke::new(1.3, c)); } else { clip.circle_filled(pos2(q.min.x + 6.0, q.center().y), 3.2, if dim { mix(t.c.bg, c, 0.4) } else { c }); }
                        let text = if *begins && col > 90.0 { format!("{} {}", hour(wall(o.start, &now), false), o.title) } else { o.title.clone() };
                        put(&clip, Rect::from_min_max(pos2(q.min.x + 13.0, q.min.y), q.max), line(ui, &text, t.small(), ink, q.width() - 14.0), ink);
                    }
                    if resp.clicked() || resp.secondary_clicked() || resp.drag_started() {
                        act = Some((o.key(), false, q));
                    }
                    if resp.double_clicked() {
                        act = Some((o.key(), true, q));
                    }
                    if resp.dragged()
                        && let Some(m) = mouse
                    {
                        ui.set_cursor_icon(CursorIcon::Grabbing);
                        if let Some(to) = day_at(m) {
                            let k = days_between(monday, to);
                            let (cx_, cy) = (k.rem_euclid(7), k.div_euclid(7));
                            let r = Rect::from_min_size(pos2(grid.min.x + cx_ as f32 * col, y + 0.0 * cy as f32), vec2(col, high));
                            let r = Rect::from_min_size(pos2(r.min.x, cell.min.y + cy as f32 * high), r.size());
                            clip.rect_stroke(r.shrink(1.0), t.round_small(), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
                        }
                        ui.ctx().debug_painter().text(m + vec2(12.0, 0.0), Align2::LEFT_CENTER, &o.title, t.small(), t.c.text_strong);
                    }
                    if resp.drag_stopped()
                        && let Some(by) = mouse.and_then(day_at).map(|to| days_between(d, to)).filter(|b| *b != 0)
                    {
                        let c = match o.days { Some((a, b)) => Change::Days(add_days(a, by), add_days(b, by)), None => { let a = umodo_kit::at_day(add_days(day_of(o.start, &now), by), umodo_kit::ms_of_day(o.start, &now), &now); Change::Time(a, a + o.long()) } };
                        moved = Some(((*o).clone(), c));
                    }
                    let resp = resp.tip(&format!("{}\n{}{}", o.title, self.say_time(o, &now), if o.place.is_empty() { String::new() } else { format!("\n{}", o.place) }));
                    pop::context_menu(&resp, |ui| self.occ_menu(ui, cx, o));
                }
                if rows.len() > room {
                    let y = cell.min.y + line_h * 1.3 + room as f32 * (line_h + 1.0);
                    let q = Rect::from_min_max(pos2(cell.min.x + 2.0, y), pos2(cell.max.x - 3.0, y + line_h));
                    if grid.contains_rect(q) {
                        let r = ui.interact(q, ui.scope_id().with(("more", d.to_string())), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                        let rest = rows.iter().skip(room).flatten().count();
                        clip.text(pos2(q.min.x + 13.0, q.center().y), Align2::LEFT_CENTER, format!("{rest} more"), t.small(), if r.hovered() { t.c.text_strong } else { t.c.text_2 });
                        pop::menu(&r, |ui| {
                            pop::menu_title(ui, &say(d, today));
                            for (o, ..) in rows.iter().flatten() {
                                if self.occ_row(ui, o, &now, chosen.as_deref() == Some(&o.key())).clicked() {
                                    act = Some((o.key(), true, q));
                                }
                            }
                        });
                    }
                }
            }
        }
        if tight {
            let r = Rect::from_min_max(pos2(all.min.x, all.max.y + 4.0), pos2(all.max.x, all.max.y + list));
            metalcore::flow::within(ui, r, "day", |ui| {
                metalcore::flow::scroll_y(ui, "day", |ui| {
                    ui.head("", &say(p.day, today));
                    let l = self.plan.between(cx, day_start(p.day, &now), day_start(add_days(p.day, 1), &now));
                    if l.is_empty() {
                        ui.faint("Nothing is planned");
                    }
                    for o in &l {
                        let r = self.occ_row(ui, o, &now, chosen.as_deref() == Some(&o.key()));
                        if r.clicked() {
                            act = Some((o.key(), true, r.rect));
                        }
                    }
                });
            });
        }
        let _ = back;
        self.over = over;
        if let Some((key, pop, r)) = act {
            self.draft = None;
            self.choose(area, &key);
            self.short = pop.then(|| (key, r.right_top()));
        } else if let Some(d) = go {
            self.show(cx, area, "Day", Some(d));
        } else if let Some((d, at)) = double {
            self.draft = Some(Draft::whole(area, d, &self.plan, &now, Some(at)));
        } else if let Some(d) = select {
            self.draft = None;
            self.short = None;
            if (d.year(), d.month()) == (first.year(), first.month()) || tight {
                self.ex.set_period(cx, area, umodo_kit::Period::new(p.scale, d));
            }
        }
        if let Some((o, c)) = moved {
            self.change(cx, area, &o, c);
        }
    }

    pub fn say_time(&self, o: &Occ, now: &umodo_formats::time::Now) -> String {
        let today = day_of(now.at, now);
        match o.days {
            Some((a, b)) if a == b => "All day".into(),
            Some((a, b)) => format!("{} to {}", say(a, today), say(b, today)),
            None => format!("{} to {}", hour(wall(o.start, now), false), hour(wall(o.end, now), false)),
        }
    }

    /// One event in a list of a day.
    pub fn occ_row(&self, ui: &mut Ui, o: &Occ, now: &umodo_formats::time::Now, lit: bool) -> egui::Response {
        let t = &self.theme;
        let time = match o.days { Some(_) => "All day".to_string(), None => hour(wall(o.start, now), false) };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(220.0), t.row()), Sense::click());
        let p = ui.painter();
        if lit || resp.hovered() {
            p.rect_filled(r, t.round_small(), if lit { t.c.raised_2 } else { t.c.row_hover });
        }
        p.circle_filled(pos2(r.min.x + 9.0, r.center().y), 3.6, t.hue(o.hue));
        put(p, Rect::from_min_max(pos2(r.min.x + 20.0, r.min.y), r.max), line(ui, &time, t.small(), t.c.text_2, 60.0), t.c.text_2);
        let mut x = r.min.x + 68.0;
        if !o.icon.is_empty() {
            icons::paint(p, pos2(x + 6.0, r.center().y), &o.icon, 13.0, t.c.text);
            x += 18.0;
        }
        put(p, Rect::from_min_max(pos2(x, r.min.y), r.max), line(ui, &o.title, t.font(), t.c.text, r.max.x - x), t.c.text);
        resp
    }

    /// The small month at the side. Dragging over days shows them side by side.
    pub fn small_month(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let t = self.theme.clone();
        let Some(p) = self.ex.period(area) else { return };
        let range = self.sights.get(&area).and_then(|s| s.range);
        if self.small.is_none_or(|s| s.1 != p.day) {
            self.small = Some((p.day.first_of_month(), p.day));
        }
        let Some((mut month, _)) = self.small else { return };
        metalcore::row(ui, |ui| {
            if ui.ico("chevron-left", "The month before").clicked() {
                month = add_months(month, -1);
            }
            ui.strong_text(&format!("{} {}", MONTHS[month.month() as usize - 1], month.year()));
            if ui.ico("chevron-right", "The month after").clicked() {
                month = add_months(month, 1);
            }
        });
        self.small = Some((month, p.day));
        let w = ui.available_width();
        let col = w / 7.0;
        let high = (col * 0.86).clamp(18.0, 30.0);
        let first = monday(month);
        let (r, resp) = ui.allocate_exact_size(vec2(w, high * 6.0 + t.row() * 0.8), Sense::click_and_drag());
        let grid = Rect::from_min_max(pos2(r.min.x, r.min.y + t.row() * 0.8), r.max);
        let painter = ui.painter().clone();
        for (n, w) in WEEKDAYS.iter().enumerate() {
            painter.text(pos2(grid.min.x + (n as f32 + 0.5) * col, r.min.y + t.row() * 0.4), Align2::CENTER_CENTER, &w[..1], t.small(), t.c.muted);
        }
        // How full each day is.
        let l = self.plan.between(cx, day_start(first, &now), day_start(add_days(first, 42), &now));
        let mut full = [0i64; 42];
        for o in l.iter().filter(|o| o.days.is_none() && o.shows != crate::plan::Shows::Free) {
            for (a, b) in o.pieces() {
                let n = days_between(first, day_of(a, &now));
                if (0..42).contains(&n) {
                    full[n as usize] += (b - a).min(DAY);
                }
            }
        }
        let day_at = |q: egui::Pos2| -> i64 { ((q.y - grid.min.y) / high).floor().clamp(0.0, 5.0) as i64 * 7 + ((q.x - grid.min.x) / col).floor().clamp(0.0, 6.0) as i64 };
        let from = ui.input(|i| i.pointer.press_origin()).filter(|o| grid.contains(*o)).map(day_at);
        let to = ui.ctx().pointer_latest_pos().map(day_at);
        let drawn = if resp.dragged() { from.zip(to).map(|(a, b)| (a.min(b), a.max(b))) } else { range.map(|(a, b)| (days_between(first, a), days_between(first, b))) };
        let (pa, pb) = p.days();
        for n in 0..42i64 {
            let d = add_days(first, n);
            let q = Rect::from_min_size(grid.min + vec2((n % 7) as f32 * col, (n / 7) as f32 * high), vec2(col, high)).shrink(1.0);
            let part = (full[n as usize] as f32 / (8 * HOUR) as f32).min(1.0);
            if part > 0.0 {
                painter.rect_filled(q, t.round_small(), mix(t.c.panel, t.c.accent, 0.08 + 0.34 * part));
            }
            let inside = drawn.map_or(p.scale != umodo_kit::Scale::Year && d >= pa && d < pb && p.scale != umodo_kit::Scale::Month || d == p.day, |(a, b)| (a..=b).contains(&n));
            if inside {
                painter.rect_stroke(q, t.round_small(), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
            }
            if resp.hovered() && ui.rect_contains_pointer(q) {
                painter.rect_filled(q, t.round_small(), t.c.row_hover);
            }
            let c = if d == today { t.c.accent } else if d.month() == month.month() { t.c.text } else { t.c.muted };
            painter.text(q.center(), Align2::CENTER_CENTER, d.day().to_string(), if d == today { t.strong_small() } else { t.small() }, c);
        }
        if resp.drag_stopped()
            && let Some((a, b)) = from.zip(to).map(|(a, b)| (add_days(first, a.min(b)), add_days(first, a.max(b))))
        {
            self.show(cx, area, "Week", Some(a));
            if a != b && let Some(s) = self.sights.get_mut(&area) {
                s.range = Some((a, b));
            }
        } else if resp.clicked()
            && let Some(d) = resp.interact_pointer_pos().filter(|q| grid.contains(*q)).map(|q| add_days(first, day_at(q)))
        {
            if let Some(s) = self.sights.get_mut(&area) {
                s.range = None;
            }
            self.ex.set_period(cx, area, umodo_kit::Period::new(p.scale, d));
        }
        resp.on_hover_cursor(CursorIcon::PointingHand).tip("Darker days are fuller. Drag over several days to see them side by side");
    }
}
