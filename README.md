<div align="center">

<img src="windows/assets/icon.png" width="120" alt="Jisr's icon">

# Jisrcord Beta

**A light, Arabic-first client mod for Discord Phoenix**

![Beta](https://img.shields.io/badge/status-beta-c8202f) ![Windows](https://img.shields.io/badge/windows-10%2B-111) ![Linux](https://img.shields.io/badge/linux-x86--64-111) [![Discord](https://img.shields.io/badge/discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/6dcpqNYBcA) ![License](https://img.shields.io/badge/license-GPL--3.0-111)

[**Download for Windows**](https://github.com/LNTR612/jisrcord/releases/download/windows-beta/jisr-installer.exe) · [Website](https://overdose.cyou/en/) · [Plugins](PLUGIN-LIST.md) · [Discord](https://discord.gg/6dcpqNYBcA) · [العربية](README.ar.md)

</div>

> [!IMPORTANT]
> **This is a beta.** Expect some bugs, and please tell us on [Discord](https://discord.gg/6dcpqNYBcA) or in [Issues](https://github.com/LNTR612/jisrcord/issues).

## Features

- **More than 190 plugins**, switched on and off in Discord's own settings.
- **Stereo microphone**, up to 510 kbps.
- **VoiceGoblin** tells you when someone you pick joins, switches or leaves voice.
- **VoiceReplay** saves the last seconds of your voice channel. Nobody there is told, so ask them first.
- **Automatic updates**, and room for your own plugins.

## Install

### Windows

1. Download [`jisr-installer.exe`](https://github.com/LNTR612/jisrcord/releases/download/windows-beta/jisr-installer.exe) and open it.
2. Pick your Discord Phoenix, or let the installer download it, and press **Install**.
3. Quit Discord from its tray icon, then start **Jisr**.

The installer is not signed, so Windows may show a SmartScreen warning.

### Linux

```sh
curl -fsSL https://github.com/LNTR612/jisrcord/releases/latest/download/install.sh | sh
```

Then get Phoenix with `jisr phoenix`, quit Discord, and start **Jisr** from your applications.

On both, your account needs access to Phoenix from Discord.

## Community

Our [Discord server](https://discord.gg/6dcpqNYBcA) is the place for problems, updates and ideas.

## For developers

The Windows code is in [`windows`](windows), and these run from Git Bash. The Linux code is at the top. You need Rust, Node.js 24 and GCC, and LLVM on Windows.

```sh
git clone https://github.com/LNTR612/jisrcord && cd jisrcord/windows
npm ci && tools/get-plugins.sh
pages/build.sh && tools/build-windows.sh && node tools/release.mjs
```

The installer ends up in `windows/dist/release`.

- [Write a plugin](PLUGINS.md)
- [Write a theme](THEMES.md)

## Disclaimer

Client mods are against Discord's Terms of Service, and using one can get your account banned. Use it at your own risk. This project is independent and not affiliated with Discord.

By [LNTR612](https://github.com/LNTR612) and [9at00](https://github.com/9at00). Credits are in [CREDITS.md](CREDITS.md), and the settings pages are built on [Sunbird](https://github.com/sunbird-tools/sunbird). Licensed under [GPL-3.0-or-later](LICENSE).
