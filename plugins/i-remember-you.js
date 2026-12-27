// @version 1.0.0
// @permissions gateway
let people = null, dirty = false;
const all = () => (people ??= jisr.storage.get("people") ?? {});
const save = () => dirty && ((dirty = false), jisr.storage.set("people", people));
jisr.plugin({
  commands: [{ name: "remember", description: "Opens the list. `remember forget` empties it.", run(text) {
    if (text === "forget") return (people = {}), (dirty = true), save(), "Forgot everyone.";
    const list = Object.entries(all()).sort((a, b) => b[1].at - a[1].at);
    jisr.page(`I Remember You (${list.length})`, list.slice(0, 200).map(([id, p]) => `${p.name} · ${p.where} · ${new Date(p.at).toISOString().slice(0, 10)} · ${id}`).join("\n") || "Nobody yet.");
  } }],
  events: { MESSAGE_CREATE(m) {
    const me = jisr.state.me()?.id;
    if (!m.author || m.author.bot || m.webhook_id || m.author.id === me || m.flags & 64) return;
    if (m.guild_id && !m.mentions?.some((u) => u.id === me)) return;
    all()[m.author.id] = { name: m.author.username, where: m.guild_id ? jisr.state.guild(m.guild_id)?.name ?? "server" : "DM", at: Date.now() };
    dirty = true;
  } },
  start: () => void setInterval(save, 5000),
  stop: save,
});
