<div align="center">

<img src="assets/icon.png" width="128" alt="أيقونة Jisr: شعار Discord أحمر على مربع أسود">

# Jisr

<b dir="rtl">كلينت مود خفيف لـDiscord Phoenix على لينكس، مكتوب من الصفر بـRust.</b>

![Platform](https://img.shields.io/badge/platform-linux%20x86--64-111) ![Discord](https://img.shields.io/badge/discord-phoenix-c8202f) ![License](https://img.shields.io/badge/license-GPL--3.0-2ea44f)

[English](README.md) · **العربية**

<span dir="ltr">[LNTR612](https://github.com/LNTR612) · [9at00](https://github.com/9at00)</span>

</div>

---

<div dir="rtl">

جسر يشغّل Phoenix ويصير gateway محلي بينه وبين Discord. البلوقنات تشتغل في هالـgateway، وكل وحدة معزولة لحالها. ملفات Discord تبقى مثل ما هي.

## المميزات

- **197 بلوقن**، والقائمة كاملة في [PLUGIN-LIST.md](PLUGIN-LIST.md).
- **الصوت:** FakeDeafen، وكاشف للي يسوونه، و dontcntrolme اللي يفك عنك الميوت والدفن ويرجعك للروم اللي ثبّتّه.
- **مايك ستريو** شغال لحاله.
- **الإعدادات داخل Discord:** قسم خاص بـJisr، فيه صفحة للبلوقنات وصفحة للتحديثات.
- **أزرار تضيفها البلوقنات** جنب الميوت والدفن، وفي قائمة السيرفرات، وفي شريط العنوان.
- **بلوقناتك أنت**، من ملف أو رابط GitHub.
- **تحديث من GitHub** لـJisr وبلوقناته واللي تضيفها. أي تحديث يطلب صلاحيات زيادة يوقف لين توافق.

## التركيب

ما فيه إصدار جاهز للتحميل للحين، فابنه بنفسك من [هنا](#البناء). ولما ينزل إصدار، هذا يركبه:

</div>

```sh
curl -fsSL https://github.com/LNTR612/jisrcord/releases/latest/download/install.sh | sh
```

<div dir="rtl">

وبعدها:

1. حمّل Discord Phoenix من Discord نفسه، حوالي 340 ميقا، بالأمر `jisr phoenix`.
2. سكّر Discord من أيقونة التراي.
3. شغّل **Jisr** من قائمة البرامج.

حسابك لازم يكون عنده وصول لـPhoenix من Discord. Jisr ما يفتح هالقفل ولا يمدد نسخة منتهية.

## الاستخدام

كل شي في إعدادات Discord تحت **Jisr Settings**. والأوامر تشتغل في أي شات:

| الأمر | وش يسوي |
|---|---|
| `;jisr` | يعرض كل الأوامر |
| `;jisr on <بلوقن>` | يشغل بلوقن، و`off` يطفيه |
| `;fd` | الدفن الوهمي |
| `;fakers` | مين مسوي دفن وهمي في رومك |
| `;pin` | يثبتك في رومك |

## بلوقناتك

حط ملف `.js` في `~/.config/jisr/plugins`، أو أضفه برابط GitHub من صفحة البلوقنات. طريقة كتابته في [PLUGINS.md](PLUGINS.md).

البلوقن ما يقدر إلا على الصلاحيات اللي كتبها، وما يشوف التوكن أبدًا. بس صلاحية `rest` تخليه يتصرف باسمك، فلا تشغل إلا اللي تثق فيه.

## البناء

تحتاج Rust و Node.js 24 ومترجم C.

</div>

```sh
git clone https://github.com/LNTR612/jisrcord && cd jisrcord
npm ci && tools/get-plugins.sh
looks/build.sh && natives/build.sh
mkdir -p target && cc -O2 -fPIC -shared -s -o target/libjisr.so native/*.c
pages/build.sh
cargo build --release && node tools/release.mjs && ./install.sh
```

<div dir="rtl">

الأمر `./install.sh --uninstall` يشيل Jisr ويخلي بلوقناتك وإعداداتك.

## الخصوصية

- الشهادة تتولد مع كل تشغيل، ومفتاحها في الذاكرة فقط، و Phoenix وحده يثق فيها.
- Jisr يفتح فقط `discord.com` والـgateway والصوت. غيرها يمر مشفر.
- البلوقنات ما تشوف طلبات الدخول ولا الدفع ولا التحقق بخطوتين.

## الشكر

[CREDITS.md](CREDITS.md) على البلوقنات، و [Sunbird](https://github.com/sunbird-tools/sunbird) على صفحات الإعدادات ([EUPL-1.2](pages/LICENSE-EUPL-1.2.txt)، والتغييرات في [`pages`](pages/README.md))، و [Nanda070](https://github.com/Nanda070/Vencord-FakeDeafenDetector) على فكرة الكاشف، و [9at00](https://github.com/9at00/dontcntrolme) على dontcntrolme. وجزء من التعريب من [arabicUi](https://github.com/viciouscal/Vencord/tree/main/src/plugins/arabicUi) لـmar (GPL-3.0)، المبني على [discord-arabic-translations](https://github.com/wickstudio/discord-arabic-translations) لـWick Studio ([MIT](lang/LICENSE-WICK-STUDIO.txt)).

الرخصة [GPL-3.0-or-later](LICENSE).

## تنبيه

تعديل Discord مخالف لشروطه وممكن يحظر حسابك. الاستخدام على مسؤوليتك. Jisr ما له علاقة بـDiscord ولا Sunbird.

</div>
