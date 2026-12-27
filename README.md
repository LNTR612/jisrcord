<div align="center">

<img src="assets/icon.png" width="128" alt="Jisr's icon: a red Discord logo on a black rounded square">

# Jisrcord

**A light client mod for Discord Phoenix on Windows and Linux, written from scratch in Rust.**

![Platform](https://img.shields.io/badge/platform-windows%20%7C%20linux%20x86--64-111) ![Discord](https://img.shields.io/badge/discord-phoenix-c8202f) ![License](https://img.shields.io/badge/license-GPL--3.0-2ea44f)

**English** · [العربية](README.ar.md)

By [LNTR612](https://github.com/LNTR612) and [9at00](https://github.com/9at00)

</div>

---

Jisr (جسر, "bridge") starts Phoenix and sits between it and Discord as a local gateway. Plugins run in that gateway, each in its own sandbox. Discord's files stay as they are.

## Features

- **More than 80 plugins**, most of them after [Equicord](https://github.com/Equicord/Equicord)'s. The full list is in [EQUICORD.md](EQUICORD.md).
- **Voice:** FakeDeafen, a detector for people who fake it, and dontcntrolme, which undoes server mutes and deafens and takes you back to the channel you pinned.
- **Stereo microphone**, on by itself.
- **Settings inside Discord:** Jisr has its own section there, with a page for plugins and one for updates.
- **Buttons that plugins add** next to mute and deafen, in the server list and in the title bar.
- **Your own plugins**, from a file or a GitHub link.
- **Updates from GitHub** for Jisr, its plugins and the ones you add. An update that asks for more permissions stays off until you agree.

## Installation

### Windows

1. Download [`jisr-installer.exe`](https://github.com/LNTR612/jisr-discordClient/releases/latest/download/jisr-installer.exe) and open it.
2. Select your Discord Phoenix, or let it download one from Discord, and press **Install**.
3. Quit Discord from its tray icon, then start **Jisr** from the desktop or the Start menu.

The installer is not signed, so Windows may show a SmartScreen warning. The same program repairs and uninstalls Jisr, and keeps your plugins and settings. It needs no administrator rights.

### Linux

```sh
curl -fsSL https://github.com/LNTR612/jisr-discordClient/releases/latest/download/install.sh | sh
```

Then:

1. Get Discord Phoenix from Discord, about 340 MB:
   ```sh
   jisr phoenix
   ```
2. Quit Discord from its tray icon.
3. Start **Jisr** from your applications.

Your account needs access to Phoenix from Discord. Jisr does not open that gate and does not extend an expired build.

## Usage

Everything is in Discord's settings under **Jisr Settings**. Commands work in any chat:

| Command | What it does |
|---|---|
| `;jisr` | Lists every command |
| `;jisr on <plugin>` | Turns a plugin on, `off` turns it off |
| `;fd` | Fake deafen |
| `;fakers` | Who fakes a deafen in your channel |
| `;pin` | Pins you to your voice channel |

## Your own plugins

Put a `.js` file in `~/.config/jisr/plugins` (`%APPDATA%\Jisr\plugins` on Windows), or add one by its GitHub link on the Plugins page. [PLUGINS.md](PLUGINS.md) explains how to write one.

A plugin can do only what its permissions say, and never sees your token. The `rest` permission lets it act as you, so turn on only plugins you trust.

## Building

You need Rust, Node.js 24 and a C compiler.

```sh
git clone https://github.com/LNTR612/jisr-discordClient && cd jisr-discordClient
git clone --depth 1 https://github.com/Equicord/Equicord ../Equicord
npm ci && node tools/port.mjs --equicord ../Equicord --out dist/equicord
mkdir -p target && cc -O2 -fPIC -shared -s -o target/libjisr.so native/phoenix.c
pages/build.sh
cargo build --release && node tools/release.mjs && ./install.sh
```

On Windows, from Git Bash with GCC (MinGW-w64) and LLVM (`clang-cl`), the last three lines are:

```sh
pages/build.sh && tools/build-windows.sh && node tools/release.mjs   # makes dist/release/jisr-installer.exe
```

The tests run against a pretend Discord:

```sh
cargo test && cargo build --features test-upstream --target-dir target/mock && node --test "test/*.test.mjs"
```

`./install.sh --uninstall` removes Jisr and keeps your plugins and settings.

## Privacy

- The certificate is made anew at every start. Its key stays in memory, and only Phoenix trusts it.
- On Windows, `jisr.dll` is loaded into Phoenix as it starts and sends it through Jisr, in memory only. Windows' own proxy and certificates stay as they are.
- Jisr opens only `discord.com`, the gateway and voice. Everything else passes through encrypted.
- Plugins never see login, payment or two-factor requests.

## Credits

[Equicord](https://github.com/Equicord/Equicord) and [Vencord](https://github.com/Vendicated/Vencord) for the plugins, [Sunbird](https://github.com/sunbird-tools/sunbird) for the settings pages ([EUPL-1.2](pages/LICENSE-EUPL-1.2.txt), changes in [`pages`](pages/README.md)), [Nanda070](https://github.com/Nanda070/Vencord-FakeDeafenDetector) for the idea of the detector, and [9at00](https://github.com/9at00/dontcntrolme) for dontcntrolme.

Jisr is [GPL-3.0-or-later](LICENSE).

## Disclaimer

Client modifications are against Discord's Terms of Service, and using one can get your account banned. Use it at your own risk. Not affiliated with Discord, Equicord or Sunbird.
