// @version 1.0.0
// @permissions gateway
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const ICONS = { desktop: "🖥️ Desktop", mobile: "📱 Mobile", web: "🌐 Browser", embedded: "🎮 Console", vr: "🥽 VR" };
const on = new Map();
const note = (p) => void (p?.client_status && on.set(p.user?.id ?? p.user_id, p.client_status));
jisr.plugin({
  commands: [{ name: "device", description: "<@user> shows their devices", run(text) {
    const id = idOf(text);
    if (!id) return "Mention someone or paste their id.";
    const now = Object.entries(on.get(id) ?? {});
    return now.length ? `<@${id}>: ${now.map(([k, s]) => `${ICONS[k] ?? k} (${s})`).join(", ")}` : `<@${id}> is offline, or Discord hasn't said.`;
  } }],
  events: {
    READY_SUPPLEMENTAL: (d) => void [d.merged_presences?.friends, ...(d.merged_presences?.guilds ?? [])].flat().forEach(note),
    PRESENCE_UPDATE: note,
  },
});
