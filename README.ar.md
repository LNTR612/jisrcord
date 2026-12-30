<div align="center">

<img src="windows/assets/icon.png" width="120" alt="أيقونة جسر">

# Jisrcord Beta

**كلينت مود عربي وخفيف لـDiscord Phoenix**

![Beta](https://img.shields.io/badge/status-beta-c8202f) ![Windows](https://img.shields.io/badge/windows-10%2B-111) ![Linux](https://img.shields.io/badge/linux-x86--64-111) [![Discord](https://img.shields.io/badge/discord-join-5865F2?logo=discord&logoColor=white)](https://discord.gg/6dcpqNYBcA) ![License](https://img.shields.io/badge/license-GPL--3.0-111)

[**تحميل لويندوز**](https://github.com/LNTR612/jisrcord/releases/download/windows-beta/jisr-installer.exe) · [الموقع](https://overdose.cyou/) · [البلوقنات](PLUGIN-LIST.md) · [Discord](https://discord.gg/6dcpqNYBcA) · [English](README.md)

</div>

> [!IMPORTANT]
> **نسخة بيتا.** ممكن تلقى فيها أخطاء. إذا صار شيء، اكتبه لنا في [الديسكورد](https://discord.gg/6dcpqNYBcA) أو [Issues](https://github.com/LNTR612/jisrcord/issues).

<div dir="rtl">

## وش فيه

- **أكثر من 190 بلوقن**، تشغّلها وتطفيها من إعدادات ديسكورد.
- **مايك ستيريو** لحد 510 kbps.
- **VoiceGoblin** ينبهك إذا الشخص اللي تختاره دخل الصوت أو انتقل أو طلع.
- **VoiceReplay** يحفظ آخر ثواني من الروم. ما يوصل تنبيه لأحد، فاستأذنهم.
- **تحديثات تلقائية**، وتقدر تضيف بلوقناتك أنت.

## التركيب

### ويندوز

1. حمّل [`jisr-installer.exe`](https://github.com/LNTR612/jisrcord/releases/download/windows-beta/jisr-installer.exe) وافتحه.
2. اختر Discord Phoenix اللي عندك، أو خله ينزّله لك، واضغط **Install**.
3. سكّر ديسكورد من أيقونته جنب الساعة، وشغّل **Jisr**.

المثبّت غير موقّع، فممكن ويندوز يعرض لك تحذير SmartScreen.

### لينكس

</div>

```sh
curl -fsSL https://github.com/LNTR612/jisrcord/releases/latest/download/install.sh | sh
```

<div dir="rtl">

بعدها نزّل Phoenix بالأمر `jisr phoenix`، وسكّر ديسكورد، وشغّل **Jisr** من قائمة البرامج.

على النظامين، حسابك لازم يكون عنده وصول لـPhoenix من ديسكورد.

## السيرفر

[سيرفر الديسكورد](https://discord.gg/6dcpqNYBcA) للشكاوي والتحديثات والأفكار.

## للمطورين

كود ويندوز في مجلد [`windows`](windows)، وتشغّل أوامره من Git Bash. وكود لينكس في المجلد الرئيسي. تحتاج Rust وNode.js 24 وGCC، وعلى ويندوز LLVM بعد.

</div>

```sh
git clone https://github.com/LNTR612/jisrcord && cd jisrcord/windows
npm ci && tools/get-plugins.sh
pages/build.sh && tools/build-windows.sh && node tools/release.mjs
```

<div dir="rtl">

المثبّت يطلع في `windows/dist/release`.

- [كيف تكتب بلوقن](PLUGINS.md)
- [كيف تكتب ثيم](THEMES.md)

## تنبيه

تعديل ديسكورد يخالف شروط استخدامهم، وممكن ينحظر حسابك. استخدامه على مسؤوليتك. المشروع مستقل وما يتبع Discord.

من [LNTR612](https://github.com/LNTR612) و[9at00](https://github.com/9at00). الحقوق والمصادر في [CREDITS.md](CREDITS.md)، وصفحات الإعدادات مبنية على [Sunbird](https://github.com/sunbird-tools/sunbird). الرخصة [GPL-3.0-or-later](LICENSE).

</div>
