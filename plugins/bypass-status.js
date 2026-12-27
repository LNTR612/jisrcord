// @version 1.0.0
// @permissions gateway
const ids = () => String(jisr.settings.users ?? "").match(/\d{15,20}/g) ?? [];
let status = null;
jisr.plugin({
  settings: { users: { type: "lines", title: "People", description: "آيدي في كل سطر", default: "" } },
  send: { 3: (p) => void (status = p.status) },
  events: {
    SESSIONS_REPLACE: (s) => void (status = (Array.isArray(s) ? s : []).find((x) => x.session_id === jisr.state.session())?.status ?? status),
    MESSAGE_CREATE(m) {
      if (status && status !== "dnd") return;
      const me = jisr.state.me()?.id;
      if (!ids().includes(m.author?.id) || (m.guild_id && !m.mentions?.some((u) => u.id === me))) return;
      jisr.toast(`${m.author.global_name || m.author.username}: ${(m.content || "📎").slice(0, 200)}`);
    },
  },
});
