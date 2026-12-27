// @version 1.0.0
// @permissions gateway fetch
const known = new Map();
async function better(id) {
  if (!known.has(id)) {
    const res = await jisr.fetch(`https://sponsor.ajay.app/api/branding?videoID=${encodeURIComponent(id)}`);
    const t = res.ok && res.json().titles?.[0];
    known.set(id, t && !t.original && (t.locked || t.votes >= 0) ? t.title.replace(/(^|\s)>(\S)/g, "$1$2") : null);
    if (known.size > 500) known.delete(known.keys().next().value);
  }
  return known.get(id);
}
async function fix(m) {
  let changed = false;
  const embeds = await Promise.all(m.embeds.map(async (e) => {
    const id = e.provider?.name === "YouTube" && /embed\/([\w-]{11})/.exec(e.video?.url ?? "")?.[1], title = id && (await better(id));
    return title && title !== e.title ? ((changed = true), { ...e, title }) : e;
  }));
  if (changed) jisr.emit("MESSAGE_UPDATE", { ...m, embeds });
}
const look = (m) => void (m.embeds?.some((e) => e.provider?.name === "YouTube") && fix(m).catch((err) => console.error(err)));
jisr.plugin({ events: { MESSAGE_CREATE: look, MESSAGE_UPDATE: look } });
