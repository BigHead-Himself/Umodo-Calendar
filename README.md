# Umodo-Calendar

**Calendar**, a main app of [Umodo](https://github.com/BigHead-Himself/Umodo-Core): first-party, its own process.
Events, and whatever else has a time in other apps.

| File | What |
|---|---|
| `src/plan.rs`, `src/repeat.rs` | Events with their repetitions, tasks, trainings and meals as one list. |
| `src/days.rs`, `src/month.rs` | Days beside each other, and weeks below each other. |
| `src/editor.rs`, `src/side.rs` | What is selected, calendars, tasks without a time. |
| `src/ics.rs` | Reads iCalendar files. |
| `tests/` | Goes through the app as somebody does who uses it, on a made-up home. |
| `examples/look.rs` | Pictures of it, for looking at changes. |

Events are items of Umodex, so every app can link to them.

Accounts of Google, Outlook and CalDAV are placeholders until there is a website for signing in.

The app talks to the core through `umodo-sdk` and draws with `metalcore`; what the main apps share is `umodo-kit`. All of
them are crates of Umodo-Core, pinned to one commit in `Cargo.toml` (`rev`) and fetched with git itself
(`.cargo/config.toml`), so with your GitHub login.

```
cargo test
cargo build --release
```

Umodo starts the app from its package. `umodo-pack` in Umodo-Core asks the program what it is (`--manifest`), makes the
package and puts it into a main folder, at `packages/apps/main/calendar/<version>`:

```
umodo-pack target/release/calendar.exe --to <main folder>
```
