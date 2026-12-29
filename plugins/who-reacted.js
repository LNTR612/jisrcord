// @version 1.1.1
// @permissions gateway rest
async function read({ channel, message }) {
  const res = await jisr.rest.get(`/channels/${channel}/messages?limit=1&around=${message}`);
  const m = res.ok && res.json().find((x) => x.id === message);
  if (!m) jisr.toast(`ما قدرت أقرأ الرسالة (${res.status})`);
  return m;
}
jisr.plugin({ settings: {
  reactionLimit: { type: "slider", title: "Reaction Limit", description: "Only show for messages with at most this many reactions", min: 1, max: 10, step: 1, default: 8 },
  reactorLimit: { type: "number", title: "Reactor Limit", description: "Only show for reactions with at most this many users who reacted (0 to always show)", default: 0 },
}, buttons: [{ id: "who", place: "message-menu", label: "Who Reacted", async onPress(target) {
  const m = await read(target);
  if (!m) return;
  if (!m.reactions?.length) return jisr.toast("ما فيه تفاعلات");
  const parts = [];
  for (const r of m.reactions.slice(0, Number(jisr.settings.reactionLimit) || 8).filter((r) => !(jisr.settings.reactorLimit > 0) || r.count <= jisr.settings.reactorLimit)) {
    const res = await jisr.rest.get(`/channels/${target.channel}/messages/${m.id}/reactions/${encodeURIComponent(r.emoji.id ? `${r.emoji.name}:${r.emoji.id}` : r.emoji.name)}?limit=50`);
    parts.push({ title: `${r.emoji.id ? `:${r.emoji.name}:` : r.emoji.name} ${r.count}`, text: res.ok ? res.json().map((u) => u.global_name || u.username).join("\n") : `HTTP ${res.status}` });
    await jisr.sleep(500);
  }
  jisr.page("Who Reacted", parts);
} }] });
