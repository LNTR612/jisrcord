<div dir="rtl">

# الـAPIs

كل اللي يقدر البلوقن يستعمله موجود في هذا المجلد، كل قسم في ملف. الشرح الكامل مع الأمثلة في [PLUGINS.md](../PLUGINS.md).

حط `// @runtime api` في أول البلوقن، وتلقى الأقسام كلها في `api`:

</div>

```js
// @version 1.0.0
// @runtime api
// @permissions gateway messages rest
const { ChatButtons, Notices } = api;
definePlugin({
  name: "Hello", description: "Says hello",
  start() { ChatButtons.addChatBarButton("hello", () => ({ tooltip: "Hello", color: "#ff3030", onClick: () => Notices.showNotice("Hello", "OK") }), "Star"); },
  stop() { ChatButtons.removeChatBarButton("hello"); },
});
```

<div dir="rtl">

## الأقسام

| الملف | وش يسوي | الدوال |
|---|---|---|
| [Commands](Commands.js) | أوامر `/` | `registerCommand` `unregisterCommand` `findOption` `sendBotMessage` `generateId` `RequiredMessageOption` `OptionalMessageOption` |
| [ContextMenu](ContextMenu.js) | خيارات في كليك يمين | `addContextMenuPatch` `removeContextMenuPatch` `addGlobalContextMenuPatch` `removeGlobalContextMenuPatch` `findGroupChildrenByChildId` |
| [Settings](Settings.js) | إعدادات البلوقن، تنحفظ تلقائي | `definePluginSettings` `Settings` `useSettings` |
| [ChatButtons](ChatButtons.js) | أزرار في شريط الكتابة | `addChatBarButton` `removeChatBarButton` |
| [MessagePopover](MessagePopover.js) | أزرار فوق الرسالة، جنب الرد | `addMessagePopoverButton` `removeMessagePopoverButton` |
| [UserArea](UserArea.js) | أزرار عند المايك | `addUserAreaButton` `removeUserAreaButton` |
| [HeaderBar](HeaderBar.js) | أزرار فوق | `addHeaderBarButton` `removeHeaderBarButton` |
| [ServerList](ServerList.js) | أزرار فوق السيرفرات | `addServerListElement` `removeServerListElement` |
| [MessageAccessories](MessageAccessories.js) | شي تحت الرسالة | `addMessageAccessory` `removeMessageAccessory` |
| [MessageDecorations](MessageDecorations.js) | شي جنب اسم صاحب الرسالة | `addMessageDecoration` `removeMessageDecoration` |
| [MemberListDecorators](MemberListDecorators.js) | شي جنب الاسم في قائمة الأعضاء | `addMemberListDecorator` `removeMemberListDecorator` |
| [MessageEvents](MessageEvents.js) | يغير الرسالة أو يوقفها قبل الإرسال والتعديل | `addMessagePreSendListener` `addMessagePreEditListener` و`remove…` |
| [MessageUpdater](MessageUpdater.js) | يعيد رسم رسالة عندك بس | `updateMessage` |
| [Badges](Badges.js) | شارات في البروفايل | `addProfileBadge` `removeProfileBadge` |
| [Notices](Notices.js) | شريط فوق Discord | `showNotice` `popNotice` `dismissNotice` |
| [Notifications](Notifications.js) | إشعار تحت | `showNotification` |
| [DataStore](DataStore.js) | حفظ بيانات | `get` `set` `update` `del` `getMany` `setMany` `entries` `clear` `createStore` |
| [Styles](Styles.js) | ألوان Discord بمتغيرات CSS | `enableStyle` `disableStyle` `toggleStyle` `classNameFactory` |
| [Themes](Themes.js) | ثيمات المستخدم، بصلاحية `themes` | `getThemesList` `getThemeData` `saveTheme` `deleteTheme` `addThemeChangeListener` |
| [UserSettings](UserSettings.js) | إعدادات الحساب في Discord | `getUserSetting` |
| [PluginManager](PluginManager.js) | يعرف وش البلوقنات الشغالة، يقرأ بس | `isPluginEnabled` `plugins` |
| [Assets](Assets.js) | صور وأيقونات Jisr، والقائمة في [assets.json](assets.json) | `icon` `image` `list` |
| [SettingsSync](SettingsSync.js) | ما يسوي شي، الإعدادات تبقى على جهازك | |

ومعها في `api`: `definePlugin` و`OptionType` و`RestAPI` و`stores` و`modals`.

## الأساس

| الملف | وش فيه |
|---|---|
| [jisr.js](jisr.js) | دوال `jisr.*`. تشتغل في كل بلوقن بدون `@runtime` |
| [core.js](core.js) | اللي مبنية عليه الأقسام |
| [shared.js](shared.js) | المشترك بين الأقسام |
| [index.js](index.js) | يجمعها ويعطيها البلوقن |

تبي تضيف قسم؟ سو ملفه هنا، وحط سطره في `API` في `src/plugins.rs`، واكتبه في هذا الجدول.

</div>
