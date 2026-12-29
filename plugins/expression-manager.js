// @version 1.1.0
// @permissions gateway rest fetch
const MOST = 256 * 1024; // what Discord takes
const CREATE = 1n << 43n, MANAGE = 1n << 30n, ADMIN = 1n << 3n;
// Only servers where Discord would let you add one
const mine = () => jisr.state.guilds().filter((g) => {
  if (g.owner_id === jisr.state.me()?.id) return true;
  const { all = [], mine = [] } = jisr.state.roles(g.id) ?? {};
  const can = all.filter((r) => r.id === g.id || mine.includes(r.id)).reduce((sum, r) => sum | BigInt(r.permissions ?? 0), 0n);
  return (can & (CREATE | MANAGE | ADMIN)) !== 0n;
});
/** Every custom emoji in a message and its reactions, or its picture when there are none. */
const found = (id) => {
  const m = jisr.state.message(id), all = new Map();
  if (!m) return [];
  const parts = [m, ...(m.message_snapshots ?? []).map((s) => s.message)];
  for (const p of parts) for (const [, a, name, emoji] of (p.content ?? "").matchAll(/<(a?):(\w+):(\d+)>/g)) all.set(emoji, { name, id: emoji, kind: a ? "gif" : "png" });
  for (const { emoji } of m.reactions ?? []) if (emoji?.id) all.set(emoji.id, { name: emoji.name, id: emoji.id, kind: emoji.animated ? "gif" : "png" });
  if (all.size) return [...all.values()];
  const image = parts.flatMap((p) => p.attachments ?? []).find((a) => /^image\/(png|jpeg|gif|webp)/.test(a.content_type ?? "") && a.size <= MOST);
  return image ? [{ name: image.filename.replace(/\.[^.]*$/, "").replace(/\W/g, "_").slice(0, 32).padEnd(2, "_"), url: image.url }] : [];
};
async function picture({ id, kind, url }) {
  // Discord takes 256 KB at most, so a big one is asked for smaller
  for (const at of url ? [url] : ["", "?size=64"].map((size) => `https://cdn.discordapp.com/emojis/${id}.${kind}${size}`)) {
    const res = await jisr.fetch(at, { base64: true });
    if (!res.ok) throw new Error(`الصورة ما تحملت (${res.status})`);
    if (res.base64.length * 0.75 <= MOST) return `data:${res.headers["content-type"]?.split(";")[0] ?? "image/png"};base64,${res.base64}`;
  }
  throw new Error("الصورة كبيرة");
}
async function add(guild, emojis) {
  let done = 0, problem = "";
  for (const one of emojis) {
    try {
      const image = await picture(one);
      let res = await jisr.rest.post(`/guilds/${guild}/emojis`, { name: one.name, image });
      const wait = res.status === 429 && Number(JSON.parse(res.text || "{}").retry_after);
      if (wait > 0 && wait <= 60) { await jisr.sleep(wait * 1000 + 200); res = await jisr.rest.post(`/guilds/${guild}/emojis`, { name: one.name, image }); }
      if (res.ok) done++;
      else {
        problem = res.status === 403 ? "ما عندك صلاحية تضيف إيموجي هناك" : JSON.parse(res.text || "{}").message ?? `HTTP ${res.status}`;
        if (res.status === 403 || res.status === 429) break;
      }
    } catch (err) { problem = err.message; }
  }
  jisr.toast(`انضاف ${done} من ${emojis.length} إلى ${jisr.state.guild(guild)?.name}${problem ? `\n${problem}` : ""}`);
}
jisr.plugin({
  history: true,
  buttons: [{ id: "clone", place: "message-menu", label: "Clone emoji",
    rows({ message }) {
      const all = found(message), to = all.length ? mine() : [];
      return to.length ? { label: all.length === 1 ? `Add :${all[0].name}: to` : `Add ${all.length} emojis to`, items: to.slice(0, 25).map((g) => ({ id: g.id, label: g.name })) } : null;
    },
    onPress: ({ message }, guild) => { const all = found(message); return all.length && guild && add(guild, all); } }],
});
