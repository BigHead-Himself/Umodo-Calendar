//! Days beside each other, with their hours from top to bottom.

use crate::plan::{Change, Occ, Of, Shows};
use crate::{Calendar, Draft};
use egui::{Align2, CursorIcon, Rect, Sense, Ui, pos2, vec2};
use jiff::civil::Date;
use metalcore::widgets::graph::WEEKDAYS;
use metalcore::widgets::lanes::duration;
use metalcore::widgets::time::{MONTHS, add_days, days_between, monday, say};
use metalcore::{Lane, LaneDid, LaneOver, Lanes, Span, Tips, icons};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use trakore::{DAY, HOUR, MINUTE};
use umodo_kit::{Period, Scale, day_of, day_start, real, wall};
use umodo_sdk::{Area, Cx};

pub fn hash(x: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish().max(2)
}

/// Rows for what takes whole days, so that nothing lies over another: the row, the first and the last column.
pub fn stacked<'a>(l: impl Iterator<Item = &'a Occ>, first: Date, days: usize) -> Vec<(usize, usize, usize, &'a Occ)> {
    let mut l: Vec<&Occ> = l.filter(|o| o.days.is_some()).collect();
    l.sort_by_key(|o| (o.start, -o.long()));
    let mut taken: Vec<Vec<bool>> = vec![];
    let mut out = vec![];
    for o in l {
        let Some((a, b)) = o.days else { continue };
        let (a, b) = (days_between(first, a).max(0) as usize, days_between(first, b).min(days as i64 - 1));
        if b < 0 || a >= days {
            continue;
        }
        let b = b as usize;
        let row = taken.iter().position(|r| !r[a..=b].iter().any(|x| *x)).unwrap_or_else(|| { taken.push(vec![false; days]); taken.len() - 1 });
        taken[row][a..=b].iter_mut().for_each(|x| *x = true);
        out.push((row, a, b, o));
    }
    out
}

impl Calendar {
    /// Which days are side by side, as many as there is room for.
    pub fn days_shown(&self, area: Area, wide: f32) -> Vec<Date> {
        let Some(p) = self.ex.period(area) else { return vec![] };
        let fit = (((wide - Lanes::RULER) / 92.0).floor() as i64).clamp(1, 14);
        if let Some((a, b)) = self.sights.get(&area).and_then(|s| s.range) {
            return (0..=days_between(a, b).min(fit - 1)).map(|n| add_days(a, n)).collect();
        }
        if p.scale == Scale::Day {
            return vec![p.day];
        }
        if fit >= 7 { (0..7).map(|n| add_days(monday(p.day), n)).collect() } else { (0..fit).map(|n| add_days(p.day, n)).collect() }
    }

    pub fn days_main(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        let today = day_of(now.at, &now);
        let t = self.theme.clone();
        let days = self.days_shown(area, ui.available_width());
        let Some(first) = days.first().copied() else { return };
        let end = add_days(first, days.len() as i64);
        let l = self.plan.between(cx, day_start(first, &now), day_start(end, &now));
        let find = self.find(area);
        let Some(s) = self.sights.get(&area) else { return };
        let mut view = s.view;
        let chosen = s.chosen.clone();

        let mut lanes: Vec<Lane> = days.iter().map(|d| Lane { start: wall(day_start(*d, &now), &now), lit: *d == today && days.len() > 1, ..Default::default() }).collect();
        let mut found: HashMap<u64, (Occ, usize)> = HashMap::new();
        let mut lit = None;
        let drafts: Vec<Occ> = self.draft.iter().filter(|d| d.area == area).map(|d| d.occ(self.plan.hue(&d.form.calendar))).collect();
        for o in l.iter().chain(&drafts).filter(|o| o.days.is_none()) {
            let key = o.key();
            let pieces = o.pieces();
            for (k, (a, b)) in pieces.iter().enumerate() {
                // What goes past midnight is in both days.
                for (n, d) in days.iter().enumerate() {
                    let (x, y) = (day_start(*d, &now), day_start(add_days(*d, 1), &now));
                    if *b <= x || *a >= y && !(a == b && *a == x) {
                        continue;
                    }
                    let id = hash((&key, k, n));
                    if chosen.as_deref() == Some(&key) {
                        lit = Some(id);
                    }
                    found.insert(id, (o.clone(), k));
                    let who = if o.people.is_empty() { String::new() } else { format!("\nWith {}", o.people.join(", ")) };
                    let to = if *b >= y { lanes[n].start + DAY as f64 } else { wall(*b, &now) };
                    lanes[n].spans.push(Span {
                        id,
                        from: wall((*a).max(x), &now),
                        to,
                        text: if o.title.is_empty() { "New event".into() } else { o.title.clone() },
                        icon: o.icon.clone(),
                        color: t.hue(o.hue),
                        about: format!("{}{}{who}{}", duration((b - a) as f64), if o.place.is_empty() { String::new() } else { format!("\n{}", o.place) }, if o.repeats { "\nRepeats" } else { "" }),
                        faint: o.shows == Shows::Tentative || !find.is_empty() && !o.title.to_lowercase().contains(&find),
                        more: if o.of == Of::Event { o.place.clone() } else { String::new() },
                        fixed: false,
                    });
                }
            }
        }

        // The names of the days and what takes all of one stand above the hours, and don't scroll with them.
        let row = t.row();
        let line = row * 0.86;
        let whole = stacked(l.iter().chain(&drafts), first, days.len());
        let rows = whole.iter().map(|w| w.0 + 1).max().unwrap_or(0).min(5);
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), row * 1.25 + (rows as f32 * (line + 2.0)).max(8.0) + 3.0), Sense::hover());
        let long = self.long_day(cx);
        let done = Lanes::new("days", &lanes, &mut view, (0.0, DAY as f64)).now(wall(now.at, &now)).down(true).hours().within().share().no_names().edit(15.0 * MINUTE as f64).chosen(lit).show(ui);
        let geo = done.geo.clone();

        // What Tracker has recorded at that time.
        if self.recorded {
            self.paint_recorded(ui, cx, &days, &geo);
        }

        let painter = ui.painter().clone();
        painter.line_segment([head.left_bottom(), head.right_bottom()], egui::Stroke::new(1.0, t.c.border));
        let mut go = None;
        for (n, d) in days.iter().enumerate() {
            let b = geo.band(n);
            let r = Rect::from_min_max(pos2(b.min.x, head.min.y), pos2(b.max.x, head.min.y + row * 1.25));
            if days.len() > 1 {
                painter.line_segment([pos2(b.min.x, head.min.y + 4.0), pos2(b.min.x, head.max.y)], egui::Stroke::new(1.0, t.c.border));
            }
            let resp = ui.interact(r, ui.scope_id().with(("day", n)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let text = if days.len() == 1 { say(*d, today) } else if n == 0 || d.day() == 1 { format!("{} {} {}", WEEKDAYS[crate::repeat::weekday(*d)], d.day(), &MONTHS[d.month() as usize - 1][..3]) } else { format!("{} {}", WEEKDAYS[crate::repeat::weekday(*d)], d.day()) };
            let color = if *d == today { t.c.accent } else if resp.hovered() { t.c.text_strong } else { t.c.text };
            painter.text(r.center(), Align2::CENTER_CENTER, text, t.strong(), color);
            if resp.tip(if days.len() == 1 { "Show the week" } else { "Show only this day" }).clicked() {
                go = Some(*d);
            }
        }
        // An empty place above the hours, for something that takes the whole day.
        let above = Rect::from_min_max(pos2(geo.area.min.x, head.min.y + row * 1.25), head.max);
        let r = ui.interact(above, ui.scope_id().with("whole"), Sense::click());
        let column = |x: f32| (0..days.len()).find(|n| geo.band(*n).x_range().contains(x));
        if r.double_clicked()
            && let Some(n) = r.interact_pointer_pos().and_then(|p| column(p.x))
        {
            self.draft = Some(Draft::whole(area, days[n], &self.plan, &now, r.interact_pointer_pos()));
        }
        let mut moved = None;
        let mut act = None;
        for (k, a, b, o) in whole.iter().filter(|w| w.0 < 5) {
            let y = above.min.y + *k as f32 * (line + 2.0);
            let r = Rect::from_min_max(pos2(geo.band(*a).min.x + 2.0, y), pos2(geo.band(*b).max.x - 2.0, y + line));
            let resp = ui.interact(r, ui.scope_id().with(("whole", o.key())), Sense::click_and_drag());
            self.bar(ui, r, o, &find, chosen.as_deref() == Some(&o.key()), resp.hovered());
            if resp.clicked() || resp.drag_started() || resp.secondary_clicked() {
                act = Some((o.key(), false, r));
            }
            if resp.double_clicked() {
                act = Some((o.key(), true, r));
            }
            if resp.dragged()
                && let Some(p) = resp.interact_pointer_pos()
            {
                ui.set_cursor_icon(CursorIcon::Grabbing);
                painter.rect_stroke(Rect::from_x_y_ranges(column(p.x).map_or(r.x_range(), |n| geo.band(n).x_range()), r.y_range()), t.round_small(), egui::Stroke::new(1.5, t.c.accent), egui::StrokeKind::Inside);
            }
            if resp.drag_stopped()
                && let (Some(n), Some((x, y))) = (resp.interact_pointer_pos().and_then(|p| column(p.x)), o.days)
            {
                let by = days_between(x, days[n]) - if x < first { 0 } else { *a as i64 - days_between(first, x) };
                if by != 0 {
                    moved = Some(((*o).clone(), Change::Days(add_days(x, by), add_days(y, by))));
                }
            }
            let resp = resp.tip(&format!("{}{}", o.title, if o.place.is_empty() { String::new() } else { format!("\n{}", o.place) }));
            metalcore::pop::context_menu(&resp, |ui| self.occ_menu(ui, cx, o));
        }

        // Tasks that are carried here get a time.
        let carried = cx.over(&done.response, &["task"]).cloned();
        if let (Some(l), Some(p)) = (carried, ui.ctx().input(|i| i.pointer.latest_pos()))
            && let Some((lane, at)) = geo.at(p)
        {
            let q = 15.0 * MINUTE as f64;
            let at = (at / q).floor() * q;
            let r = geo.span(lane, at, at + long as f64);
            painter.rect_stroke(r.shrink(1.0), t.round_small(), egui::Stroke::new(1.5, t.c.accent), egui::StrokeKind::Inside);
            if cx.dropped(&done.response, &["task"]).is_some() {
                let a = real(at, &now);
                for id in &l.items {
                    self.plan.items.put(cx, id, crate::plan::obj(serde_json::json!({"start": umodo_formats::time::utc_text(a), "end": umodo_formats::time::utc_text(a + long)})), "It has no time again");
                }
            }
        }

        if view != self.sights.get(&area).map_or(view, |s| s.view)
            && let Some(s) = self.sights.get_mut(&area)
        {
            s.view = view;
            cx.changed(area);
        }
        self.over = match done.over {
            LaneOver::Span(..) | LaneOver::Moment(..) => "event",
            LaneOver::End(..) => "end",
            LaneOver::Lane(_) => "free-time",
            _ if ui.rect_contains_pointer(above) => "all-day",
            _ if ui.rect_contains_pointer(head) => "day",
            _ => "",
        };
        let shift = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
        match done.did {
            Some(LaneDid::Clicked { id, .. } | LaneDid::Menu { id, .. }) => {
                if let Some((o, _)) = found.get(&id) {
                    act = Some((o.key(), false, Rect::NOTHING));
                }
            }
            Some(LaneDid::Double { lane, id }) => {
                if let Some((o, k)) = found.get(&id) {
                    let (a, b) = o.pieces()[*k];
                    act = Some((o.key(), true, geo.span(lane, wall(a, &now), wall(b, &now))));
                }
            }
            Some(LaneDid::New { lane, from, to }) => {
                let (a, b) = (real(from, &now), real(to, &now));
                let brushed = (shift.0 || shift.1).then(|| chosen.as_deref().and_then(|c| self.plan.find(cx, c))).flatten();
                match brushed {
                    Some(o) => {
                        let l = if shift.0 { add(o.pieces(), (a, b)) } else { take(o.pieces(), (a, b)) };
                        moved = Some((o, if l.is_empty() { Change::Gone } else { Change::Blocks(l) }));
                    }
                    None => self.draft = Some(Draft::new(area, a, b, &self.plan, Some(geo.span(lane, from, to).right_top()))),
                }
            }
            Some(LaneDid::Empty { lane, at }) => {
                // A click beside something that is open only closes it.
                if self.draft.take().is_none() && self.short.take().is_none() {
                    let q = 15.0 * MINUTE as f64;
                    let at = (at / q).floor() * q;
                    let a = real(at, &now);
                    self.draft = Some(Draft::new(area, a, a + long, &self.plan, Some(geo.span(lane, at, at + long as f64).right_top())));
                }
            }
            Some(LaneDid::Changed { id, from, to, lane, was }) => {
                if let Some((o, k)) = found.get(&id) {
                    let mut l = o.pieces();
                    let (a, b) = l[*k];
                    // One that goes past midnight is moved as a whole.
                    let old = (wall(a, &now), wall(b, &now));
                    let cut = (days.get(was).map_or(false, |d| a < day_start(*d, &now)), days.get(was).map_or(false, |d| b > day_start(add_days(*d, 1), &now)));
                    let shown = lanes.get(was).and_then(|x| x.spans.iter().find(|s| s.id == id)).map_or(old, |s| (s.from, s.to));
                    let new = if (to - from - (shown.1 - shown.0)).abs() < 1.0 { (old.0 + from - shown.0, old.1 + from - shown.0) } else { (if cut.0 { old.0 } else { from }, if cut.1 { old.1 } else { to }) };
                    let _ = lane;
                    if o.id.is_empty() {
                        if let Some(d) = &mut self.draft {
                            (d.form.start, d.form.end) = (real(new.0, &now), real(new.1, &now));
                        }
                    } else {
                        l[*k] = (real(new.0, &now), real(new.1, &now));
                        let c = if l.len() > 1 { Change::Blocks(join(l)) } else { Change::Time(l[0].0, l[0].1) };
                        moved = Some((o.clone(), c));
                    }
                }
            }
            _ => {}
        }
        // The menu of a block.
        if let LaneOver::Span(_, id) | LaneOver::End(_, id) = done.over {
            self.menu = found.get(&id).map(|f| f.0.clone());
        } else if !metalcore::pop::is_open(&done.response) && ui.input(|i| i.pointer.any_pressed()) {
            self.menu = None;
        }
        if let Some(o) = self.menu.clone() {
            metalcore::pop::context_menu(&done.response, |ui| self.occ_menu(ui, cx, &o));
        }

        if let Some((key, pop, r)) = act {
            self.draft = None;
            self.choose(area, &key);
            self.short = pop.then(|| (key, r.right_top()));
        }
        if let Some((o, c)) = moved {
            self.change(cx, area, &o, c);
        }
        if let Some(d) = go {
            let p = self.ex.period(area).map_or(Scale::Day, |p| p.scale);
            self.show(cx, area, if days.len() == 1 && p == Scale::Day { "Week" } else { "Day" }, Some(d));
        }
    }

    /// Something that takes whole days, or one line of a month.
    pub fn bar(&self, ui: &Ui, r: Rect, o: &Occ, find: &str, lit: bool, over: bool) {
        let t = &self.theme;
        let p = ui.painter();
        let faint = o.shows == Shows::Tentative || !find.is_empty() && !o.title.to_lowercase().contains(find);
        let c = t.hue(o.hue);
        let back = if faint { metalcore::theme::mix(t.c.bg, c, 0.3) } else if over { metalcore::theme::mix(c, t.c.text_strong, 0.12) } else { c };
        p.rect_filled(r, t.round_small(), back);
        if lit {
            p.rect_stroke(r, t.round_small(), egui::Stroke::new(1.5, t.c.text_strong), egui::StrokeKind::Inside);
        }
        let ink = if faint { t.c.text } else { metalcore::widgets::lanes::on(back) };
        let mut x = r.min.x + 5.0;
        if !o.icon.is_empty() {
            icons::paint(p, pos2(x + 6.0, r.center().y), &o.icon, 12.0, ink);
            x += 16.0;
        }
        let q = Rect::from_min_max(pos2(x, r.min.y), pos2(r.max.x - 3.0, r.max.y));
        metalcore::draw::put(p, q, metalcore::draw::line(ui, if o.title.is_empty() { "New event" } else { &o.title }, t.small(), ink, q.width()), ink);
    }

    /// A narrow lane beside each day: what was in front at that time.
    fn paint_recorded(&mut self, ui: &mut Ui, cx: &Cx, days: &[Date], geo: &metalcore::widgets::lanes::Geo) {
        let now = cx.now();
        let own = self.plan.past.device(cx);
        let p = ui.painter().with_clip_rect(geo.area);
        let mouse = ui.ctx().pointer_hover_pos();
        for (n, d) in days.iter().enumerate() {
            let (a, b) = (day_start(*d, &now), day_start(add_days(*d, 1), &now));
            if a > now.at {
                continue;
            }
            let hand = self.plan.past.read(cx, "tracker.project", a, b);
            let front = self.plan.past.read(cx, &format!("{own}/core/app.focus"), a, b);
            for r in front.values().flatten() {
                let y = geo.span(n, wall(r.t, &now), wall(r.end().min(b - 1), &now));
                let q = Rect::from_min_max(pos2(y.max.x - 7.0, y.min.y), pos2(y.max.x - 1.0, y.max.y));
                let app = r.v["app"].as_str().or(r.v.as_str()).unwrap_or("");
                if app.is_empty() || q.height() < 0.5 {
                    continue;
                }
                let of = hand.values().flatten().find(|h| h.t <= r.t && h.end() > r.t).and_then(|h| h.v["project"].as_str().map(String::from));
                let hue = of.as_deref().and_then(|p| self.plan.items.named("project", p)).and_then(|p| p.number("hue")).map_or(umodo_explore::views::hue_of(app), |h| h as f32);
                p.rect_filled(q, 1.0, self.theme.hue(hue).gamma_multiply(0.75));
                if mouse.is_some_and(|m| q.expand2(vec2(2.0, 0.0)).contains(m)) {
                    metalcore::pop::tip_at(ui, q.expand2(vec2(2.0, 1.0)), ("recorded", n, r.t), &format!("{app}\n{}{}\n{}", of.map_or(String::new(), |o| format!("{o}\n")), r.v["title"].as_str().unwrap_or(""), duration(r.d as f64)));
                }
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

    pub fn show(&mut self, cx: &mut Cx, area: Area, seek: &str, day: Option<Date>) {
        let saved = self.ex.ex.shelf.borrow().seeks.iter().find(|x| x.name == seek).cloned();
        if let (Some(e), Some(x)) = (self.ex.ex.get(area), saved) {
            e.take(&x);
        }
        if let Some(s) = self.sights.get_mut(&area) {
            s.range = None;
        }
        let Some(p) = self.ex.period(area) else { return };
        let scale = crate::SEEKS.iter().find(|s| s.0 == seek).map_or(p.scale, |s| s.1);
        self.ex.set_period(cx, area, Period::new(scale, day.unwrap_or(p.day)));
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

    #[test]
    fn whole_days_have_rows() {
        let d = |n| jiff::civil::date(2026, 11, n);
        let o = |a, b| Occ { days: Some((d(a), d(b))), start: a as i64, end: b as i64 + 1, ..Default::default() };
        let l = [o(14, 17), o(16, 16), o(18, 25), o(22, 22)];
        let s: Vec<_> = stacked(l.iter(), d(16), 7).iter().map(|x| (x.0, x.1, x.2)).collect();
        assert_eq!(s, [(0, 0, 1), (1, 0, 0), (0, 2, 6), (1, 6, 6)]);
    }
}
