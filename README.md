<div dir="rtl">

# Jisr

كلينت مود خفيف لـ **Discord Phoenix** على لينكس (x86-64). مكتوب من الصفر بـ Rust.

المطورين: [LNTR612](https://github.com/LNTR612) و [9at00](https://github.com/9at00)

Jisr يشغل Phoenix ويصير gateway محلي بينه وبين Discord. البلوقنات تشتغل في هالـgateway، فما يحقن شي في واجهة Discord ولا يعدل ملفاته.

## التركيب

</div>

```sh
curl -fsSL https://github.com/LNTR612/jisr-discordClient/releases/latest/download/install.sh | sh
jisr phoenix        # يحمل آخر Discord Phoenix رسمي من Discord، حوالي 340 ميقا
```

<div dir="rtl">

سكّر Discord من أيقونة التراي، وبعدها شغل **Jisr** من قائمة البرامج. كل شي من إعدادات Discord، ثم **Jisr Settings**. و `;jisr` في أي شات يعرض الأوامر، و `;jisr on اسم` يشغل بلوقن.

حسابك لازم يكون عنده وصول لـPhoenix من Discord. Jisr ما يفتح هالقفل ولا يمدد نسخة منتهية.

## وش فيه

- **الستريو** شغال تلقائي، ويتعدل في الذاكرة فقط. إذا غيّر Discord كود الصوت يوقف لحاله، والمايك يرجع مونو.
- **قسم "Jisr Settings" داخل إعدادات Discord**: صفحة Jisr، وصفحة Plugins بنفس ترتيب Equicord، وصفحة Updater. لو كرّش Discord بسببه يطفي لحاله، و `;jisr pages` يرجعه.
- **التحديث من GitHub** لـJisr ولبلوقناته وللبلوقنات اللي تضيفها. أي تحديث يطلب صلاحيات زيادة يوقف لين توافق عليه.
- **87 بلوقن**. الشغال من البداية: FakeDeafen (`;fd`) و FakeDeafenDetector (`;fakers`) و dontcntrolme (`;pin`) و NoTrack و ReadAll و MuteAll و MessageLogger و VoiceLog.

## بلوقناتك

حط ملف `.js` في `~/.config/jisr/plugins`، أو أضفه من صفحة Plugins برابط GitHub. الشرح الكامل في [`PLUGINS.md`](PLUGINS.md)، ومعه الأزرار والخيارات اللي يضيفها البلوقن داخل Discord. كل بلوقن معزول، وما يقدر إلا على الصلاحيات اللي كتبها، وما يشوف التوكن. بس انتبه: صلاحية `rest` تخليه يتصرف باسمك، فلا تشغل إلا اللي تثق فيه.

## بلوقنات Equicord

أغلب بلوقنات Equicord (374) تعدل واجهة الويب، و Phoenix برنامج أصلي ما فيه هالواجهة، فما تشتغل عليه. اللي هنا نوعين:

- **من كود Equicord نفسه** وتتحدث معه: ClearURLs, GoogleThat, Ingtoninator, MessageNotifier, MoreCommands, PolishWording, Signature, Unindent, WriteUpperCase.
- **مكتوبة من جديد** بنفس الفكرة: القائمة كاملة في [EQUICORD.md](EQUICORD.md).

تبي تجرب بلوقن Vencord أو Equicord ثاني؟

</div>

```sh
npm ci && node tools/port.mjs --plugin path/to/plugin --out .
```

<div dir="rtl">

يعطيك ملف `.js` جاهز، أو يقول لك وش يمنعه.

## البناء

</div>

```sh
git clone --depth 1 https://github.com/Equicord/Equicord ../Equicord
npm ci && node tools/port.mjs --equicord ../Equicord --out dist/equicord
mkdir -p target && cc -O2 -fPIC -shared -s -o target/libjisr.so native/phoenix.c
pages/build.sh
cargo build --release && node tools/release.mjs && ./install.sh
# الاختبارات، على Discord وهمي:
cargo test && cargo build --features test-upstream --target-dir target/mock && node --test test/
```

<div dir="rtl">

للنشر: ارفع رقم الإصدار في `Cargo.toml` وادفع على `main`، والـworkflow يبني ويختبر وينشر. اللي يركب من إصدارك يتحدث منه تلقائي.

## الخصوصية والمخاطر

- الشهادة تتولد مع كل تشغيل، ومفتاحها في الذاكرة فقط، و Phoenix وحده يثق فيها.
- يفتح فقط `discord.com` والـgateway والصوت. غيرها يمر مشفر، ومنه الدخول بـ QR.
- البلوقنات ما تشوف طلبات الدخول ولا الدفع ولا التحقق بخطوتين.
- تعديل Discord مخالف لشروطه وممكن يحظر حسابك. الاستخدام على مسؤوليتك.

الرخصة [GPL-3.0-or-later](LICENSE)، لأن فيه كود من Vencord و Equicord. صفحات الإعدادات مبنية على [Sunbird](https://github.com/sunbird-tools/sunbird) ورخصتها [EUPL-1.2](pages/LICENSE-EUPL-1.2.txt)، والتغييرات في [`pages`](pages/README.md). فكرة FakeDeafenDetector من [Nanda070](https://github.com/Nanda070/Vencord-FakeDeafenDetector)، و dontcntrolme من [9at00](https://github.com/9at00/dontcntrolme).

</div>
