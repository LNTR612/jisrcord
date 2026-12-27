# Jisr

كلينت مود لـ Discord Phoenix على لينكس. Jisr يشغل Phoenix ويصير gateway محلي بينه وبين Discord، والبلوقنات تشتغل داخل هالـgateway، كل واحد في QuickJS لحاله.

المطورين: LNTR612 و 9at00. لا تضف Claude كمؤلف أو `Co-Authored-By` في الـcommits، ولا في الـPRs، ولا في ملفات البلوقنات.

## وين كل شي

| المكان | وش فيه |
|---|---|
| `plugins/` | البلوقنات المكتوبة لـJisr، كل واحد ملفين: `id.js` و `id.json` |
| `dist/equicord/` | بلوقنات مبنية من كود Equicord. تتولد بـ`tools/port.mjs`، لا تعدلها بيدك |
| `src/prelude.js` | الـAPI اللي يشوفه البلوقن (`jisr.*`). هذا المرجع إذا شكيت في دالة |
| `src/plugins.rs` | محرك البلوقنات والصلاحيات |
| `src/gateway.rs`، `proxy.rs`، `state.rs` | الـgateway، وطلبات HTTP والأوامر، واللي يعرفه Jisr عن السيرفرات والصوت |
| `pages/` | واجهة الإعدادات والأزرار: `jisr.patch` فوق نسخة محددة من Sunbird |
| `native/phoenix.c` | الستريو |
| `test/` | Discord وهمي، واختبار لكل بلوقن |
| `PLUGINS.md` | شرح الـAPI كامل للناس |

## إضافة بلوقن

1. اختر `id` بحروف إنجليزية صغيرة وأرقام وشرطات، مثل `voice-stats`. لازم يكون نفس اسم الملفين.
2. اكتب `plugins/<id>.js`:

   ```js
   // @version 1.0.0
   // @permissions gateway messages
   jisr.plugin({
     settings: { on: { type: "switch", title: "On", description: "", default: true } },
     commands: [{ name: "hi", description: "[name]", run: (text, { channel, args }) => `Hi ${text}` }],
     buttons: [{ id: "hi", place: "titlebar", icon: "Star", label: "Hi", onPress: () => jisr.toast("Hi") }],
     beforeMessage(m) { if (jisr.settings.on) m.content = m.content?.trim(); },
     events: { MESSAGE_CREATE: (m) => (m.content === "x" ? false : undefined) },
     start() {},
     stop() {},
   });
   ```

3. اكتب `plugins/<id>.json`:

   ```json
   {
     "name": "VoiceStats",
     "description": "الوصف بالعربي · The description in English",
     "authors": [{ "name": "LNTR612" }, { "name": "9at00" }],
     "based_on": [{ "name": "someone", "id": "123456789012345678" }],
     "github": "https://github.com/owner/repo",
     "website": "https://example.com"
   }
   ```

   `based_on` لصاحب الفكرة أو الكود الأصلي، ولا تحذفه من بلوقن مبني على شغل غيرك. `id` و `github` و `website` اختيارية: اللي ما تعرفه احذفه، ولا تخترع آيدي.
4. أضف له اختبار في `test/plugins.test.mjs` بـ`run('<id>', settings, async t => { ... })`. اختبار "every plugin is tested" يفشل بدونه.
5. حدّث `EQUICORD.md` إذا كان من Equicord: `node tools/equicord-list.mjs <مجلد Equicord>`.

## قواعد البلوقن

- **القيمة الراجعة** من `events` و `send` و `beforeMessage`: `undefined` يخليه مثل ما هو، `false` يحذفه، وكائن يحل محله. الدوال هذي متزامنة. الشغل اللي ينتظر سوّه في الخلفية، وبعدها `jisr.emit("MESSAGE_UPDATE", {...})`.
- **أقل صلاحيات ممكنة** من `gateway messages requests rest fetch`. زيادة صلاحية على بلوقن موجود توقف تحديثه عند الناس لين يوافقون.
- **طافي افتراضيًا**. `// @default on` فقط إذا طلب المستخدم.
- **لا Node ولا متصفح**: ما فيه `require` ولا `Buffer` ولا `atob` ولا `Intl` ولا DOM. الموجود: `fetch` و `URL` و `setTimeout` و `console` و `BigInt`.
- **الحالة (op 3) والصوت (op 4)**: خذ آخر نسخة من `send` وعدّل عليها ثم أرسلها بـ`jisr.send`، عشان ما تكشف شي أخفاه بلوقن ثاني.
- بعد `VOICE_STATE_UPDATE` انتظر `setTimeout(fn, 50)` قبل ما تقرأ `jisr.state`، لأنها تتحدث بعد البلوقن.
- **نظّف في `stop`** أي شي غيرته عند Discord.
- الأماكن للأزرار: `account` و `servers` و `titlebar` فقط. اسم الأيقونة لازم يكون موجود داخل Phoenix.
- البلوقن اللي يعدّل شكل الواجهة (ألوان، قوائم) ما يمدي هنا، لأن Phoenix مو صفحة ويب. قل هالشي بدل ما تكتب بلوقن ما يسوي شي.

## تعديل بلوقن أو حذفه

- **تعديل**: ارفع `@version` في ملف `.js`، وعدّل اختباره.
- **حذف**: احذف `plugins/<id>.js` و `plugins/<id>.json` وسطر اختباره، ثم حدّث `EQUICORD.md` والعدد في `README.md`. التحديث يشيله من عند الناس.
- **بلوقن من كود Equicord**: القائمة في `tools/equicord.json`. الإضافة والحذف من هناك، ثم `node tools/port.mjs --equicord <مجلد Equicord> --out dist/equicord`.
- **تجربة بلوقن بدون بناء**: حط الملفين في `~/.config/jisr/plugins`، وشغله من Jisr Settings ← Plugins أو `;jisr on <id>`.

## البناء والاختبار

```sh
npm ci
git clone --depth 1 https://github.com/Equicord/Equicord ../Equicord
node tools/port.mjs --equicord ../Equicord --out dist/equicord
mkdir -p target && cc -O2 -fPIC -shared -s -o target/libjisr.so native/phoenix.c
pages/build.sh                                                    # بطيء أول مرة
cargo build --features test-upstream --target-dir target/mock     # نسخة الاختبار
cargo test && node --test test/
node --test --test-name-pattern='^voice-stats$' test/plugins.test.mjs   # بلوقن واحد
cargo build --release && node tools/release.mjs && ./install.sh   # التركيب عندك
```

- الاختبارات كلها على Discord وهمي. لا تختبر على حساب حقيقي، ولا تسكر Discord المستخدم إلا بإذنه.
- اختبر الأثر الفعلي. مثال غلطة صارت: اختبار ترجمة كان يبحث عن أي حرف عربي، ونجح من رسالة المساعدة والبلوقن خربان.
- إذا غيرت كود Rust أعد بناء `target/mock` قبل الاختبارات.

## النشر

ارفع `version` في `Cargo.toml` وادفع على `main`. `.github/workflows/release.yml` يبني ويختبر وينشر، والناس يتحدثون تلقائي. لا تدفع إلا إذا طلب المستخدم.

## خطوط حمراء

- لا تتخطى قفل الوصول لـPhoenix ("No Access") ولا انتهاء النسخة.
- البلوقن ما يشوف التوكن أبدًا، ولا طلبات الدخول والدفع والتحقق بخطوتين. لا تفتح لها طريق.
- لا تتحايل على حجب المواقع. إذا رفض موقع طلباتنا استخدم خدمة مفتوحة رسميًا.
- لا تحط توكن أو إيميل أو آيدي أحد بدون إذنه في الكود أو الـcommits.
- لا ترفع ملفات Discord نفسها.
