<div align="center">

<img src="assets/icon.png" width="128" alt="أيقونة Jisr: شعار Discord أحمر على مربع أسود">

# Jisr

<b dir="rtl">كلينت مود خفيف لـDiscord Phoenix على ويندوز ولينكس، مكتوب من الصفر بـRust.</b>

![Platform](https://img.shields.io/badge/platform-windows%20%7C%20linux%20x86--64-111) ![Discord](https://img.shields.io/badge/discord-phoenix-c8202f) ![License](https://img.shields.io/badge/license-GPL--3.0-2ea44f)

[English](README.md) · **العربية**

<span dir="ltr">[LNTR612](https://github.com/LNTR612) · [9at00](https://github.com/9at00)</span>

</div>

---

<div dir="rtl">

جسر يشغّل Phoenix ويصير gateway محلي بينه وبين Discord. البلوقنات تشتغل في هالـgateway، وكل وحدة معزولة لحالها. ملفات Discord تبقى مثل ما هي.

## المميزات

- **أكثر من 80 بلوقن**، أغلبها على أفكار [Equicord](https://github.com/Equicord/Equicord). القائمة كاملة في [EQUICORD.md](EQUICORD.md).
- **الصوت:** FakeDeafen، وكاشف للي يسوونه، و dontcntrolme اللي يفك عنك الميوت والدفن ويرجعك للروم اللي ثبّتّه.
- **مايك ستريو** شغال لحاله.
- **الإعدادات داخل Discord:** قسم خاص بـJisr، فيه صفحة للبلوقنات وصفحة للتحديثات.
- **أزرار تضيفها البلوقنات** جنب الميوت والدفن، وفي قائمة السيرفرات، وفي شريط العنوان.
- **بلوقناتك أنت**، من ملف أو رابط GitHub.
- **تحديث من GitHub** لـJisr وبلوقناته واللي تضيفها. أي تحديث يطلب صلاحيات زيادة يوقف لين توافق.

## التركيب

### ويندوز

1. حمّل [`jisr-installer.exe`](https://github.com/LNTR612/jisr-discordClient/releases/latest/download/jisr-installer.exe) وافتحه.
2. اختر Discord Phoenix اللي عندك، أو خله يحمله لك من Discord، واضغط **Install**.
3. سكّر Discord من أيقونة التراي، وبعدها شغّل **Jisr** من سطح المكتب أو قائمة ابدأ.

الانستولر غير موقّع، فممكن ويندوز يعرض تحذير SmartScreen. من نفس البرنامج تصلح Jisr أو تحذفه، وبلوقناتك وإعداداتك تبقى. ما يحتاج صلاحيات مدير.

### لينكس

</div>

```sh
curl -fsSL https://github.com/LNTR612/jisr-discordClient/releases/latest/download/install.sh | sh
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

حط ملف `.js` في `~/.config/jisr/plugins` (على ويندوز `%APPDATA%\Jisr\plugins`)، أو أضفه برابط GitHub من صفحة البلوقنات. طريقة كتابته في [PLUGINS.md](PLUGINS.md).

البلوقن ما يقدر إلا على الصلاحيات اللي كتبها، وما يشوف التوكن أبدًا. بس صلاحية `rest` تخليه يتصرف باسمك، فلا تشغل إلا اللي تثق فيه.

## البناء

تحتاج Rust و Node.js 24 ومترجم C.

</div>

```sh
git clone https://github.com/LNTR612/jisr-discordClient && cd jisr-discordClient
git clone --depth 1 https://github.com/Equicord/Equicord ../Equicord
npm ci && node tools/port.mjs --equicord ../Equicord --out dist/equicord
mkdir -p target && cc -O2 -fPIC -shared -s -o target/libjisr.so native/phoenix.c
pages/build.sh
cargo build --release && node tools/release.mjs && ./install.sh
```

<div dir="rtl">

على ويندوز، من Git Bash ومعك GCC (MinGW-w64) و LLVM (`clang-cl`)، آخر ثلاث أسطر تصير:

</div>

```sh
pages/build.sh && tools/build-windows.sh && node tools/release.mjs   # يطلع dist/release/jisr-installer.exe
```

<div dir="rtl">

الأمر `./install.sh --uninstall` يشيل Jisr ويخلي بلوقناتك وإعداداتك.

## الخصوصية

- الشهادة تتولد مع كل تشغيل، ومفتاحها في الذاكرة فقط، و Phoenix وحده يثق فيها.
- على ويندوز، `jisr.dll` يتحمل داخل Phoenix وقت التشغيل ويوجهه لـJisr في الذاكرة فقط. ما يغير بروكسي ويندوز ولا شهاداته.
- Jisr يفتح فقط `discord.com` والـgateway والصوت. غيرها يمر مشفر.
- البلوقنات ما تشوف طلبات الدخول ولا الدفع ولا التحقق بخطوتين.

## الشكر

[Equicord](https://github.com/Equicord/Equicord) و [Vencord](https://github.com/Vendicated/Vencord) على البلوقنات، و [Sunbird](https://github.com/sunbird-tools/sunbird) على صفحات الإعدادات ([EUPL-1.2](pages/LICENSE-EUPL-1.2.txt)، والتغييرات في [`pages`](pages/README.md))، و [Nanda070](https://github.com/Nanda070/Vencord-FakeDeafenDetector) على فكرة الكاشف، و [9at00](https://github.com/9at00/dontcntrolme) على dontcntrolme.

الرخصة [GPL-3.0-or-later](LICENSE).

## تنبيه

تعديل Discord مخالف لشروطه وممكن يحظر حسابك. الاستخدام على مسؤوليتك. Jisr ما له علاقة بـDiscord ولا Equicord ولا Sunbird.

</div>
