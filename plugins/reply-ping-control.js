// @version 1.0.0
// @permissions gateway
const ids = () => String(jisr.settings.users ?? "").match(/\d{15,20}/g) ?? [];
jisr.plugin({
  settings: { users: { type: "lines", title: "Still ping me", description: "آيدي في كل سطر", default: "" } },
  events: { MESSAGE_CREATE(m) {
    const me = jisr.state.me()?.id;
    if (m.referenced_message?.author?.id !== me || ids().includes(m.author?.id) || m.content?.includes(`<@${me}>`)) return;
    return { ...m, mentions: (m.mentions ?? []).filter((u) => u.id !== me) };
  } },
});
