# The pages inside Discord's settings

`libjisr-pages.so` (`jisr-pages.dll` on Windows) draws the "Jisr Settings" section in Discord Phoenix. It is a changed copy of part of
[Sunbird](https://github.com/sunbird-tools/sunbird), by its authors, under the [EUPL-1.2](LICENSE-EUPL-1.2.txt).
`jisr.patch` is every change, on the commit in `SUNBIRD_COMMIT`:

- the pages show Jisr's plugins and settings, over loopback (`crates/runtime/src/jisr.rs`)
- the Plugins page shows a card for each plugin
- only the settings hooks are installed. Discord's access gate and build expiry are left alone, and
  Sunbird's plugin engine is never started
- two settings locators that Discord Phoenix 2.0.102204 on Linux needs

`./build.sh` builds it, on Windows from Git Bash. The rest of Jisr does not need it: without it, `;jisr on <plugin>` in a chat does the switching.
