<div dir="rtl">

# اصنع بلوقن لـ Jisr

البلوقن ملف `.js`، وجنبه ملف معلومات `.json`. حطهم في `~/.config/jisr/plugins`، أو أضفه من **إعدادات Discord ← Jisr Settings ← Plugins**، وشغله من هناك. مثال كامل في [`plugins.example.js`](plugins.example.js).

## أبسط بلوقن

</div>

```js
// @version 1.0.0
jisr.plugin({
  commands: [{ name: "hello", description: "[name]", run: (args) => `Hi ${args}` }],
});
```

<div dir="rtl">

شغله واكتب `;hello سالم` في أي شات. الرد يطلع لك وحدك.

## ملف المعلومات

حط جنب `hello.js` ملف اسمه `hello.json`، بنفس الاسم:

</div>

```json
{
  "name": "Hello",
  "description": "Says hi",
  "authors": [{ "name": "سالم", "id": "123456789012345678" }],
  "github": "https://github.com/you/hello",
  "website": "https://example.com"
}
```

<div dir="rtl">

- `id` آيدي حسابك في Discord. تطلع صورتك في صفحة البلوقن، وضغطة عليها تفتح حسابك. تقدر تكتب أكثر من شخص.
- `github` و `website` يطلعون كأزرار. اللي ما عندك احذفه، وما يطلع له شي.
- إذا بنيت على شغل غيرك اكتبه في `based_on` بنفس شكل `authors`.
- الملف كله اختياري. `@version` و `@permissions` يبقون في ملف `.js`.
- إذا أضاف أحد بلوقنك برابط GitHub، Jisr ياخذ الملفين.

## الأزرار والخيارات

كل بلوقن يضيف أزراره بنفسه، في ثلاث أماكن:

| `place` | المكان |
|---|---|
| `account` | جنب المايك والسماعة |
| `servers` | فوق السيرفرات |
| `titlebar` | شريط العنوان، جنب المساعدة |

</div>

```js
jisr.plugin({
  settings: { loud: { type: "switch", title: "Loud", description: "", default: false } },
  buttons: [
    {
      id: "wave",
      place: "account",
      icon: "Star",                                  // a Discord icon's name, or an <svg>
      label: () => (jisr.settings.loud ? "HI" : "Hi"), // the tooltip
      active: () => jisr.settings.loud,              // colored while true
      danger: true,                                  // red instead of blue while active
      options: true,                                 // an arrow beside it that opens these settings
      onPress: () => (jisr.settings.loud = !jisr.settings.loud),
    },
  ],
});
```

<div dir="rtl">

- `label` و `icon` و `active` تكون قيمة أو دالة، وتنقرأ من جديد مع كل ضغطة أو تغيير إعداد. إذا تغير شي ثاني استدع `jisr.redraw()`.
- `const b = jisr.button({...})` يضيف زر وقت التشغيل، وبعدها `b.update({...})` و `b.remove()`.
- `options` يطلع سهم في `account` و `titlebar` فقط.

## الإعدادات

الأنواع: `switch`، `text`، `lines` (عدة أسطر)، `number`، `slider` (مع `min` و `max` و `step`)، `select` (مع `options: [{ label, value }]`). اقرأها من `jisr.settings.name`، و `onChange` يشتغل إذا غيّرها المستخدم.

## الصلاحيات

اكتب اللي تحتاجه بس، في سطر `// @permissions`. بدونها الدالة ترمي خطأ.

| الصلاحية | تعطيك |
|---|---|
| `gateway` | `events` و `send` و `jisr.state` و `jisr.emit` و `jisr.send` |
| `messages` | `beforeMessage` و `beforeEdit` |
| `requests` | اعتراض طلبات التطبيق، مثل `"POST /channels/*/typing"` |
| `rest` | `jisr.rest.get/post/put/patch/delete` باسم المستخدم |
| `fetch` | `jisr.fetch` لمواقع ثانية |

البلوقن ما يشوف التوكن أبدًا، ولا طلبات الدخول والدفع.

## الأحداث

</div>

```js
// @permissions gateway
jisr.plugin({
  events: {
    // Any gateway event: change it by returning an object, hide it by returning false
    MESSAGE_CREATE: (m) => (m.content === "spoiler" ? false : undefined),
    VOICE_SPEAKING: ({ user_id }) => console.log(user_id),
  },
  start() {}, // when it turns on
  stop() {},  // when it turns off: undo what you changed
});
```

<div dir="rtl">

وعندك: `jisr.storage.get/set` للحفظ، `jisr.toast(text)` لإشعار داخل Discord تحت يمين، `jisr.page(title, [{ title, text }])` لصفحة داخل Discord، `jisr.reply(channel, text)` لرسالة ما يشوفها غيره، `jisr.sleep(ms)`، و `jisr.state.me/user/guild/channel/voice/relationship`.

## النشر

ارفع الملف على GitHub، والناس يضيفونه برابطه. إذا رفعت `@version` يتحدث عندهم تلقائي. وإذا طلبت صلاحيات جديدة يوقف لين يوافقون.

عندك بلوقن Vencord أو Equicord؟ `node tools/port.mjs --plugin path/to/plugin --out .` يحوله، أو يقول لك وش يمنعه.

</div>
