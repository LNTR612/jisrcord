// @version 1.0.0
// @permissions gateway
const ids = () => String(jisr.settings.users ?? "").match(/\d{15,20}/g) ?? [];
jisr.plugin({
  settings: { users: { type: "lines", title: "Users", description: "آيدي في كل سطر", default: "" } },
  // The flag Discord itself puts on @silent messages
  events: { MESSAGE_CREATE: (m) => (ids().includes(m.author?.id) ? { ...m, flags: (m.flags ?? 0) | 4096 } : undefined) },
});
