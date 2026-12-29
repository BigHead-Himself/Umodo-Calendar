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
    // It is always there: without any of its areas, the core knows what goes on now.
    let mut q = w.window("launcher", "main", json!({}));
    q.shell.apps.wake();
    assert!(q.shell.apps.running.contains_key("calendar"));
    let coffee = json!({"title": "Coffee", "start": "2026-11-18T14:20:00Z", "end": "2026-11-18T14:50:00Z"});
    let id = w.call("calendar", "item.say", json!({"acts": [{"is": "event", "set": coffee}]}))[0].clone();
    until(&mut q, "it says what goes on", |_| w.held("calendar:") == ["calendar:busy", "calendar:now/Coffee"]);
    w.call("calendar", "item.say", json!({"acts": [{"item": id, "gone": true}]}));
    until(&mut q, "it is over", |_| w.held("calendar:").is_empty());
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
