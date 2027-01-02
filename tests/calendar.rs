//! Events are typed in, dragged, repeated, changed for later ones only, and taken back.

use serde_json::{Value, json};
use umodo_try::{World, rest, run, until};

/// What was said about things, the newest last.
fn log(w: &World) -> Vec<Value> {
    let mut l = vec![];
    for e in std::fs::read_dir(w.home.join("your-stuff/umodex")).unwrap().flatten() {
        for f in std::fs::read_dir(e.path()).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "jsonl")) {
            l.extend(std::fs::read_to_string(f.path()).unwrap().lines().filter_map(|x| serde_json::from_str::<Value>(x).ok()));
        }
    }
    l
}

fn said(w: &World, text: &str) -> usize {
    log(w).iter().filter(|v| v.to_string().contains(text)).count()
}

#[test]
fn events() {
    let w = World::with("calendar", vec![umodo_calendar::app]);
    // Without any of its areas it doesn't run, and the core knows what goes on.
    let mut q = w.window("launcher", "main", json!({}));
    w.ends(&mut q, "calendar");
    w.second(&mut q);
    assert!(q.shell.apps.running.contains_key("calendar"));
    w.ends(&mut q, "calendar");
    assert!(w.held("calendar:").is_empty());
    let coffee = json!({"title": "Coffee", "start": "2026-11-18T14:20:00Z", "end": "2026-11-18T14:50:00Z"});
    let id = w.call("calendar", "item.say", json!({"acts": [{"is": "event", "set": coffee}]}))[0].clone();
    let second = |_: &umodo_try::Quiet| w.core.look_after_apps();
    until(&mut q, "the core knows what goes on", |q| { second(q); w.held("calendar:") == ["calendar:busy", "calendar:now/Coffee"] });
    w.ends(&mut q, "calendar");
    assert_eq!(w.held("calendar:"), ["calendar:busy", "calendar:now/Coffee"]);
    w.call("calendar", "item.say", json!({"acts": [{"item": id, "gone": true}]}));
    until(&mut q, "it is over", |q| { second(q); w.held("calendar:").is_empty() });

    // It is started for its reminders. One that comes late says how much time is left, and only once for each event.
    let class = json!({"title": "Pottery class", "start": "2026-11-18T14:50:00Z", "end": "2026-11-18T15:50:00Z", "reminders": [5, 10, 15], "shows": "free"});
    let id = w.call("calendar", "item.say", json!({"acts": [{"is": "event", "set": class}]}))[0].clone();
    until(&mut q, "the core knows of it", |q| { second(q); w.core.left()["calendar"]["at"] == json!(w.core.now().at + 5 * 60_000_000) });
    w.ends(&mut q, "calendar");
    w.clock(&mut q, "14:35");
    until(&mut q, "it is reminded of", |q| { second(q); q.says("Pottery class, in 15 min") });
    assert_eq!(w.held("calendar:"), ["calendar:soon/Pottery class"]);
    until(&mut q, "the next one is known", |_| w.core.left()["calendar"]["at"] == json!(w.core.now().at + 5 * 60_000_000));
    w.ends(&mut q, "calendar");
    w.clock(&mut q, "14:47");
    until(&mut q, "it is reminded of again", |q| { second(q); q.says("Pottery class, in 3 min") });
    assert!(!q.says("Pottery class, in 10 min") && !q.says("Pottery class, in 5 min"));
    w.clock(&mut q, "14:51");
    w.second(&mut q);
    assert_eq!(w.held("calendar:"), ["calendar:now/Pottery class", "calendar:soon/Grading, first half"]);
    w.ends(&mut q, "calendar");
    w.call("calendar", "item.say", json!({"acts": [{"item": id, "gone": true}]}));
    w.clock(&mut q, "14:30");
    drop(q);
    let mut q = w.window("calendar", "explore", json!({}));
    q.size(1500.0, 900.0);
    until(&mut q, "the week is there", |q| q.says("Wed 18") && q.says("Color test"));

    // Typed in plain words, it goes to its day.
    run(&mut q, "calendar", "quick", json!({}));
    rest(&mut q);
    q.write("Boiler check Friday 15:00 for 45 min");
    rest(&mut q);
    q.hot("Enter");
    until(&mut q, "it is in the week", |q| q.says("Boiler check"));
    until(&mut q, "it is written down", |_| said(&w, "Boiler check") > 0);
    assert!(log(&w).iter().any(|v| v.to_string().contains("2026-11-20T15:00:00Z")) && log(&w).iter().any(|v| v.to_string().contains("2026-11-20T15:45:00Z")), "{:?}", log(&w).last());

    // A quarter of an hour later with a key, and back again.
    run(&mut q, "calendar", "move-down", json!({}));
    until(&mut q, "it is later", |_| said(&w, "2026-11-20T15:15:00Z") > 0);
    let n = said(&w, "2026-11-20T15:00:00Z");
    run(&mut q, "calendar", "undo", json!({}));
    until(&mut q, "it is where it was", |_| said(&w, "2026-11-20T15:00:00Z") > n);

    // Dragged out over free time, it asks for its title first.
    let (a, sat) = (q.need("08:00"), q.need("Sat 21"));
    let x = sat.center().x + 20.0;
    q.drag((x, a.center().y + 3.0), (x, a.center().y + 40.0));
    rest(&mut q);
    q.write("Market walk");
    rest(&mut q);
    q.hot("Enter");
    until(&mut q, "it is there", |q| q.says("Market walk"));

    // One of a repeated event asks which ones are meant. The later ones become a series of their own.
    q.click("Swimming");
    rest(&mut q);
    run(&mut q, "calendar", "move-down", json!({}));
    rest(&mut q);
    q.click("This and all later ones");
    until(&mut q, "there are two series", |_| said(&w, "2026-11-16") > 0 && said(&w, "2026-11-17T07:15:00Z") > 0);

    // The month shows it too, and the agenda goes on from today.
    run(&mut q, "calendar", "show-month", json!({}));
    until(&mut q, "the month is there", |q| q.says("Nov 1") && q.says("Dec 1"));
    run(&mut q, "calendar", "show-agenda", json!({}));
    until(&mut q, "the agenda is there", |q| q.says("Tomorrow") && q.says("Boiler check"));

    // Gone, and back.
    q.click("Boiler check");
    rest(&mut q);
    run(&mut q, "calendar", "delete", json!({}));
    until(&mut q, "it is gone", |q| !q.stage.texts.iter().any(|t| t.0 == "Boiler check" && t.1.min.x > 300.0 && t.1.max.x < 1200.0));
    run(&mut q, "calendar", "undo", json!({}));
    until(&mut q, "it is back", |q| q.says("Boiler check"));
}
