// @version 1.0.0
// @permissions gateway
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const at = new Map();
jisr.plugin({
  settings: { leave: { type: "switch", title: "Also when they leave", description: "", default: false } },
  events: { VOICE_STATE_UPDATE(s) {
    if (jisr.state.relationship(s.user_id) !== 1) return;
    const before = at.has(s.user_id) ? at.get(s.user_id) : null;
    at.set(s.user_id, s.channel_id);
    if (before === s.channel_id) return;
    const place = `${jisr.state.channel(s.channel_id ?? before)?.name ?? "?"} · ${jisr.state.guild(s.guild_id)?.name ?? ""}`;
    if (s.channel_id && !before) jisr.toast(`🟢 ${named(s.user_id)} دخل ${place}`);
    else if (!s.channel_id && before && jisr.settings.leave) jisr.toast(`🔴 ${named(s.user_id)} طلع من ${place}`);
  } },
  start() { for (const g of jisr.state.guilds()) for (const s of jisr.state.voiceInGuild(g.id)) at.set(s.user_id, s.channel_id); },
});
