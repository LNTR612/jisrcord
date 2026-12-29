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
- أي كود من برّه ملفك (`eval` أو `Function` أو سطر `// @native`) يوقف البلوقن لين المستخدم يضغط سماح. الرفض يطفيه.
- إذا بلوقنك ما يتطبق إلا مع تشغيل Discord، اكتب `// @restart`، ويطلع زر Restart Now لما أحد يشغله أو يطفيه.
- إذا أضاف أحد بلوقنك برابط GitHub، Jisr ياخذ الملفين.

## الأزرار والخيارات

كل بلوقن يضيف أزراره بنفسه، في هذي الأماكن:

| `place` | المكان |
|---|---|
| `account` | جنب المايك والسماعة |
| `servers` | فوق السيرفرات |
| `titlebar` | فوق، في شريط العنوان جنب المساعدة |
| `composer` | شريط كتابة الرسالة |
| `message-bar` | الشريط اللي يطلع فوق الرسالة، جنب الرد. لازم له `icon` باسم من أيقونات Discord |
| `message-menu` | قائمة الرسالة، وهي نفسها اللي تفتح من "المزيد" (…) |
| `voice-people` | قدام صور الناس اللي تحت الروم الصوتي. `people: () => [ids]` عند مين يطلع، و`on: () => [ids]` عند مين يكون أحمر، و`onPress: ({ user })`، و`each: (id) => ({ label, icon, off })` للي يختلف من شخص لشخص (الكلام اللي يطلع فوق الزر، والأيقونة، و`off` زر باهت ما ينضغط)، و`right: () => true` يحطه بعد الاسم. Jisr يركب مكانه فقط لما VoiceButtons شغال |
| `members` | فوق قائمة الأعضاء. دايرتين مع رقمين من `label` لأول عنصرين في `items`: الأول أخضر والثاني رمادي. ما ينضغط |

</div>

```js
jisr.plugin({
  settings: { loud: { type: "switch", title: "Loud", description: "", default: false } },
  buttons: [
    {
      id: "wave",
      place: "account",
      icon: "Star",                                  // a name from jisr.assets
      label: () => (jisr.settings.loud ? "HI" : "Hi"), // the tooltip
      active: () => jisr.settings.loud,              // colored while true
      color: "#ffaa00",                              // paints the icon: a CSS colour, or danger, positive, brand, warn
      danger: true,                                  // red instead of blue while active
      options: true,                                 // an arrow beside it that opens these settings
      onPress: () => (jisr.settings.loud = !jisr.settings.loud),
    },
  ],
});
```

<div dir="rtl">

- `label` و `icon` و `color` و `active` تكون قيمة أو دالة، وتنقرأ من جديد مع كل ضغطة أو تغيير إعداد. إذا تغير شي ثاني استدع `jisr.redraw()`.
- `const b = jisr.button({...})` يضيف زر وقت التشغيل، وبعدها `b.update({...})` و `b.remove()`.
- `options` يطلع سهم في `account` و `titlebar` فقط.
- `color` يشتغل في `account` و`servers` و`titlebar` و`composer`. القوائم وشريط الرسالة ألوانهم من Discord، وفي القوائم `danger: true` يخلي الصف أحمر.

## الصور والأيقونات

البلوقن ما يجيب أيقونة من عنده. يستعمل اللي داخل Jisr بس:

</div>

```js
jisr.assets.list();          // { icons: [...], images: [...] }: every name there is
jisr.assets.icon("Star");    // for `icon`: Discord's own icons, and Jisr's: phone, computer, web, vr, ghost, controller, controller-off
jisr.assets.image("logo");   // for `image`: logo, makers
```

<div dir="rtl">

اسم مو موجود يرمي خطأ. وبلوقن يحط رسمة `<svg>` من عنده ما يشتغل، ويطلع السبب في صفحته.

## قوائم كليك يمين

نفس `buttons`، بس `place` يكون `channel-menu` (روم أو قناة) أو `server-menu` أو `message-menu` أو `user-menu`، أو `card` لبطاقة فوق Voice Connected (`label` و`under` و`image`، أو `items` فيها `image` لصور دائرية جنب بعض، وتطلع إذا `visible()` صح):

</div>

```js
buttons: [{
  id: "tools",
  place: "channel-menu",
  label: "Voice Tools",
  visible: ({ channel }) => jisr.state.channel(channel)?.type === 2, // asked each time the menu opens
  items: [{ id: "count", label: "Count", onPress: ({ channel }) => jisr.toast(jisr.state.voiceIn(channel).length) }],
}],
```

<div dir="rtl">

- `items` يفتح قائمة فرعية. بدونها حط `onPress` على الزر نفسه.
- توصلك `{ channel }` أو `{ server }` أو `{ user }` أو `{ message, channel }`، على حسب القائمة.

**في بلوقنات Jisr نفسها لا تحط أوامر.** خلها أزرار وخيارات في كليك يمين، إلا إذا البلوقن الأصلي كان فيه أمر من الأساس. واللي ترجعه `onPress` كنص يطلع إشعار.

إذا تحتاج نص من المستخدم، افتح له مربع كتابة. وتقدر تحط أزرار داخل الصفحات:

</div>

```js
onPress: async ({ user }) => {
  const name = await jisr.ask("New name", "old one"); // null if they closed it
  if (name) jisr.page("Names", [{ title: name, text: "...", buttons: [{ label: "Remove", danger: true, onPress: () => {} }] }]);
}
```

<div dir="rtl">

## صف داخل البروفايل

`place: "profile"` يحط صف تحت الـBio في البروفايل الصغير. `show` تقدر تاخذ وقتها، وترجع صور دائرية (3 بالكثير) و`more` للباقي، أو لا شي إذا ما تبي الصف يطلع:

</div>

```js
buttons: [{
  id: "notes", place: "profile", label: "Notes",
  show: async ({ user }) => ({ images: ["https://…"], more: 2 }),
  onPress: ({ user }) => jisr.toast(user),
}],
```

<div dir="rtl">

ورابط `discord://-/users/<id>` في `jisr.open` يفتح البروفايل الصغير مكان الضغطة. داخل الإعدادات يفتح الكامل، لأن الصغير يطلع تحتها.

## صفحة فيها ناس

جزء `jisr.page` اللي فيه `image` يصير صف: صورة واسم وتاريخ وتصويت. و`write` يحط مربع كتابة ثابت تحت، يرسل بـEnter أو بالزر. مثال كامل في `review-db.js`:

</div>

```js
jisr.page("Notes", [
  { image: "https://…", user: "123456789012345678", title: "سالم", note: "1/2/2026", text: "...", score: 3, vote: 1, onUp() {}, onDown() {} },
  { image: "https://…", title: "me", text: "...", onRemove() {} }, // also: tag, icons, bright
], { key: "notes", write: { hint: "Write a note", onSend: (text) => {} } }); // onPress in place of onSend: only to press
```

<div dir="rtl">

وإذا حطيت `time` يصير سطر في سجل: وقت، وتحته `since`، وعلامة ملونة، والصورة، والاسم، واللي صار. و`actions` أيقونات صغيرة تنضغط بعد الكلام. و`{ line: "..." }` خط فاصل فيه كلام، مثل اليوم. و`button` كلام ينضغط تحت كل شي. مثال كامل في `voice-log.js`:

</div>

```js
jisr.page("Log", [
  { line: "MON DEC 28 2026" },
  { image: "https://…", user: "123456789012345678", time: "12:11 PM", since: "start of call", mark: { icon: "MicrophoneSlash", color: "#da3e44" },
    title: "سالم", text: "Server muted", actions: [{ icon: "Star", onPress() {} }] },
], { button: { label: "Clear logs", onPress() {} } });
```

<div dir="rtl">

نفس `key` مع `update: true` يغيّر الصفحة وهي مفتوحة، وما يفتحها إذا سكرها المستخدم.

## قاعدة بيانات

مع `// @permissions db`. لكل بلوقن ملفه، وما يوصل لملف غيره. الحد 256 ميجا، وأي أمر ياخذ أكثر من 5 ثواني يوقف:

</div>

```js
await jisr.db.exec("CREATE TABLE IF NOT EXISTS seen (id TEXT PRIMARY KEY, at INTEGER)"); // several, all or none
await jisr.db.run("INSERT OR REPLACE INTO seen VALUES (?, ?)", [id, Date.now()]);        // { changes, id }
const rows = await jisr.db.all("SELECT * FROM seen WHERE at > ?", [0]);                  // [{ id, at }]
```

<div dir="rtl">

خزن الآيديات `TEXT`، لأنها أكبر من أرقام JavaScript.

## النوافذ والرسم داخل Discord

`jisr.window` نافذة فيها عناصر تحكم، وهي: `stack` و`row` و`card` و`heading` و`text` و`input` و`select` و`switch` و`slider` و`tabs` و`button` و`notice` و`badge` و`icon` و`image` و`divider`.

</div>

```js
let name = "";
const body = () => ({ type: "stack", gap: 10, children: [
  { type: "heading", title: "New tag" },
  { type: "input", id: "name", value: name, placeholder: "Name", action: "name" },
  { type: "switch", id: "all", label: "In every server", value: true, action: "all" },
] });
const w = jisr.window({
  title: "Tags", size: "md", body: body(), // sm, md or lg
  footer: [{ label: "Cancel", action: "cancel" }, { label: "Save", variant: "primary", action: "save" }],
  onAction(action, value) { // value is text: what was typed, "true" or "false", or what was picked
    if (action === "name") name = value;
    if (action === "cancel") w.close();
  },
});
w.update({ body: body() });

jisr.notice({ text: "A spot is free", button: "Join", onPress: () => {} }); // stays until it is answered
jisr.draw("message", (id) => [{ text: "under it", color: "muted" }]);        // "message", "name" or "member"
jisr.refresh("message", id);                                                 // ask again
jisr.keepMessage(id, content);                                               // Discord deleted it: put it back when the channel loads
jisr.forgetMessage(id);                                                         // no longer: it stays away when the channel loads
jisr.timeZone("Asia/Riyadh");                                                // { valid, timeZone, offsetSeconds, abbreviation }
```

جسر يحدد سرعة `jisr.rest` و`jisr.send` لكل البلوقنات: كم طلب مع بعض، ثم واحد كل كم ثانية. وإذا قال Discord "انتظر"، يوقف الكل. فلا تعيد الطلب بنفسك، وإذا رجع لك 429 وقّف.

<div dir="rtl">

قطعة `jisr.draw` فيها `text` أو `icon` ولون `color`. و`tint` يلون نص الرسالة، و`row` يلون خلفيتها. القطعة عند `member` تقدر تحط زر يطلع لما الماوس على الشخص: `button` أيقونته و`tip` كلامه و`onPress`. النص والأيقونات نفسها ما تنضغط، فحط أزرارها في كليك يمين. و`keep: true` يخلي الرسالة ظاهرة بعد ما يحذفها المستخدم بنفسه، لأن Discord يشيلها من الشاشة قبل ما يوصل الخبر لجسر.

## الإعدادات

الأنواع: `switch`، `text`، `lines` (عدة أسطر)، `number`، `slider` (مع `min` و `max` و `step`)، `select` (مع `options: [{ label, value }]`)، و`button` زر داخل الإعدادات: `{ type: "button", title: "Clean up", label: "Clean", danger: true, onPress() {} }`. اقرأها من `jisr.settings.name`، و `onChange` يشتغل إذا غيّرها المستخدم.

## الصلاحيات

اكتب اللي تحتاجه بس، في سطر `// @permissions`. بدونها الدالة ترمي خطأ.

| الصلاحية | تعطيك |
|---|---|
| `gateway` | `events` و `send` و `jisr.state` و `jisr.emit` و `jisr.send` |
| `messages` | `beforeMessage` و `beforeEdit` |
| `requests` | اعتراض طلبات التطبيق، مثل `"POST /channels/*/typing"` |
| `rest` | `jisr.rest.get/post/put/patch/delete` باسم المستخدم |
| `fetch` | `jisr.fetch` لمواقع ثانية |
| `db` | `jisr.db`: قاعدة SQLite محلية للبلوقن وحده |
| `themes` | `jisr.themes.list/read/write/delete`: يقرأ ثيمات المستخدم، ويكتب ثيماته هو بس |

البلوقن ما يشوف التوكن أبدًا، ولا طلبات الدخول والدفع. أي حقل مثل `token` يوصلك مكانه `hidden-by-jisr`، وأي طلب أو رابط فيه توكن حساب يوقف.

## قوانين لكل بلوقن

- **يشتغل على لينكس وويندوز بنفس الملف.** لا تكتب مسارات ولا أشياء تخص نظام واحد. وإذا تغير الكلام بس، اسأل `jisr.os` (`"linux"` أو `"windows"`).
- **ما يترك شي وراه.** Jisr يقفل المؤقتات والقاعدة والنوافذ لما ينطفي البلوقن. وأي شي غيرته برّا، مثل ميوت أو حالة، رجّعه في `stop()`. وأي قائمة تكبر مع الوقت حط لها حد.
- **له لوق.** Jisr يكتب متى اشتغل ومتى وقف وكم فيه من زر وإعداد. واللي يسويه البلوقن لغيرك، مثل الطرد، اكتبه بـ `console.info`.

## أوامر /

أمر فيه `slash: true` يطلع في قائمة `/` حقت Discord بخياراته. بدونها ينكتب بـ `//` في الشات.

</div>

```js
commands: [{
  slash: true, name: "roll", description: "Rolls a die",
  options: [{ name: "sides", description: "How many", type: "integer", required: true, choices: [{ name: "six", value: 6 }] }],
  run: ({ sides }, { channel }) => `You got ${Math.ceil(Math.random() * sides)}`, // only you see it. { send: "..." } goes to the channel
}],
```

<div dir="rtl">

الأنواع: `text` و`integer` و`number` و`boolean` و`user` و`channel` و`role` و`mentionable`. المستخدم والقناة والرتبة يوصلك رقمهم. الاسم حروف صغيرة وأرقام و`-` و`_`. إذا بلوقنين لهم نفس الاسم، يشتغل الأول.

## مجلد api

حط `// @runtime api` فوق، وتلقى كل الأقسام في `api`. كل قسم له ملف في [مجلد api](api/README.md)، والجدول هناك فيه كل الدوال:

</div>

```js
// @version 1.0.0
// @runtime api
// @permissions gateway messages rest
const { ChatButtons, Commands, MessagePopover, Notices, Settings } = api;
const settings = Settings.definePluginSettings({ loud: { type: api.OptionType.BOOLEAN, description: "Loud", default: false } });
definePlugin({
  name: "Shout", description: "Says it loud", settings,
  commands: [{ name: "shout", description: "Loud", options: [Commands.RequiredMessageOption], execute: (args) => ({ content: Commands.findOption(args, "message", "").toUpperCase() }) }],
  start() {
    ChatButtons.addChatBarButton("shout", () => ({ tooltip: "Loud", color: settings.store.loud ? "danger" : undefined, onClick: () => (settings.store.loud = !settings.store.loud) }), "Star");
    MessagePopover.addMessagePopoverButton("shout", (message) => ({ label: "Read it", icon: "Star", onClick: () => Notices.showNotice(message.content, "OK") }));
  },
  stop() { ChatButtons.removeChatBarButton("shout"); MessagePopover.removeMessagePopoverButton("shout"); },
});
```

<div dir="rtl">

- **ما فيه React ولا webpack ولا patches**، لأن Phoenix مو متصفح. بدل JSX رجّع كائن: زر `{ tooltip, icon, color, onClick }`، ورسم `{ type: "text", text, color }` مثل عناصر النوافذ.
- `Styles.enableStyle({ name, css })` يغير متغيرات ألوان Discord بس، مثل `--bg-primary`.
- `Themes` يحتاج صلاحية `themes`.
- `PluginManager` يقرأ بس: ما فيه بلوقن يشغل أو يطفي غيره.
- أمر فيه أوامر فرعية يطلع كل فرع لحاله: `/deck-draw`.
- `MessageEvents.addMessageClickListener` و`SettingsSync` و`Styles.setStyleVars` ما تسوي شي، ويطلع تنبيه في اللوق.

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

`VOICE_AUDIO` يجي كل كم ثانية وأنت في روم: `{ channel, users: [{ user_id, packets }] }`، وهو عدد حزم الصوت اللي وصلت من كل شخص. اعتمد عليه لمعرفة من يتكلم، لأن `VOICE_SPEAKING` يجي عند الاتصال بس.

وعندك: `jisr.storage.get/set` للحفظ، `jisr.toast(text)` لإشعار داخل Discord تحت يمين، `jisr.markRead([server])` يضغط Mark As Read حق Discord على السيرفرات (بعد ضغطة من المستخدم)، `jisr.state.unreadServers()` غير المقروء لكل سيرفر، `await jisr.state.loadSettings()` إعدادات الحساب حتى لو ما وصلت مع الدخول، `jisr.state.sees(channel)` تشوف القناة أو لا، `jisr.plain(text)` يحط الأسماء والأوقات بدل `<@id>` و`<t:…>`، `jisr.page(title, [{ title, text }])` لصفحة داخل Discord، `jisr.reply(channel, text)` لرسالة ما يشوفها غيره، `jisr.copy(text)` و`jisr.open(url)` بعد ضغطة من المستخدم، `jisr.write(text)` يكتب في مربع الرسالة والمستخدم هو اللي يرسل (بعد ضغطة)، `jisr.save(name, text)` يحفظ ملف في التنزيلات (بعد ضغطة)، `jisr.play(url, volume)` صوت، `jisr.speak(text)` ينطق، `jisr.theme(css)` ألوان Discord، `jisr.sleep(ms)`، `jisr.selfVoice("mute")` أو `"deafen"` يضغط زر الميوت أو الدفن حقك أنت (بعد ضغطة)، `jisr.arabic()` إذا Discord بالعربي، و `jisr.state.me/user/guild/channel/voice/relationship`، و`jisr.state.presence(id)` و`jisr.state.friendSince(id)` لأصدقائك.

مكان `account` يوسع زرين. إذا صاروا أكثر، الباقي يدخل ورا سهم، والمستخدم يختار وش يبقى برّا بالدبوس.

## النشر

ارفع الملف على GitHub، والناس يضيفونه برابطه. إذا رفعت `@version` يتحدث عندهم تلقائي. وإذا طلبت صلاحيات جديدة يوقف لين يوافقون.

</div>

## صف يتغيّر حسب اللي ضغطت عليه

بدل `label` و`items` الثابتة، حط `rows(target)`: ترجع `{ label, items }` أو لا شي. و`onPress(target, item)` يجيه رقم الخيار.

```js
buttons: [{ id: "copy", place: "message-menu", label: "Copy",
  rows: ({ message }) => jisr.state.message(message)?.content ? { label: "Copy text" } : null,
  onPress: ({ message }) => jisr.copy(jisr.state.message(message).content) }],
```

`jisr.state.message(id)` يحتاج `history: true` داخل `jisr.plugin`، و`wholeReady: true` يعطيك READY كامل وتقدر تعدله. وعندك `jisr.state.roles(server)` و`jisr.state.channels(server)` و`jisr.state.active()` للروم المفتوح.
