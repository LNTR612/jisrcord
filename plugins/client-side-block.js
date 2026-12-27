// @version 1.0.0
// @permissions gateway
const ids = () => String(jisr.settings.users ?? "").match(/\d{15,20}/g) ?? [];
const drop = (get) => (d) => (ids().includes(get(d)) ? false : undefined);
jisr.plugin({
  settings: { users: { type: "lines", title: "Hide", description: "آيدي في كل سطر", default: "" } },
  events: { MESSAGE_CREATE: drop((m) => m.author?.id), MESSAGE_UPDATE: drop((m) => m.author?.id), TYPING_START: drop((t) => t.user_id), MESSAGE_REACTION_ADD: drop((r) => r.user_id) },
});
