# FeatherLight

A plugin of its own that makes Discord Phoenix lighter, on Windows and Linux. Discord draws as often as the display refreshes, so a 240 Hz display makes it draw up to 240 times a second. FeatherLight lets fewer of those through, and gives memory back that Discord holds and does not use.

**Anyone with access to this repository may change it**, on either system. It belongs to neither `linux/` nor `windows/`; both take it from here.

| Here | What it is |
|---|---|
| `featherlight.js` | The plugin: its settings, and what it tells the library |
| `featherlight.json` | Its name, description and authors |
| `library/src/lib.rs` | The part both systems share, and the function the plugin calls |
| `library/src/pace.rs` | When a frame is due and when memory goes back, with tests |
| `library/src/windows.rs`, `linux.rs` | How drawing is slowed on each system |

## Settings

| Setting | Default | |
|---|---|---|
| Frames per second in Discord | 60 | Raise it for smoother scrolling, up to 240 |
| Frames per second behind other apps | 30 | |
| Give memory back | on | After 10 seconds in another app, and every 5 minutes |

It is on unless turned off in Jisr Settings → Plugins, or with `;jisr off featherlight`. If Discord ever crashes with it on, Jisr starts Discord again without it.

## Changing it

1. Change the files here. Raise `@version` in `featherlight.js`, and `version` in `library/Cargo.toml` if the library changed.
2. Test: `cd library && cargo test`, then `node --test --test-name-pattern='^featherlight$' test/plugins.test.mjs` in `windows/`.
3. Build it alone: `cargo build --release --lib` in `library/`. To try it, put `featherlight.dll` in `%LOCALAPPDATA%\Jisr\native` (`libfeatherlight.so` in `~/.local/share/jisr/native`) while Discord is closed.
4. Write it in the log in `../CLAUDE.md`, commit and push.
5. Publish it with the next release, as `../CLAUDE.md` says. Everyone gets it with Jisr's own update.

It comes from [9at00/featherlight](https://github.com/9at00/featherlight). The library is under EUPL-1.2.
