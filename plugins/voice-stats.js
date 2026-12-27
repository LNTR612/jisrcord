// @version 1.0.0
// @permissions gateway
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const since = new Map(); // who is with me now -> from when
const total = () => jisr.storage.get("total") ?? {};
function look() {
  const me = jisr.state.me()?.id, mine = me && jisr.state.voice(me)?.channel_id, now = Date.now();
  const here = new Set(mine ? jisr.state.voiceIn(mine).map((s) => s.user_id).filter((id) => id !== me) : []);
  const done = [...since].filter(([id]) => !here.has(id));
  if (done.length) {
    const t = total();
    for (const [id, from] of done) { t[id] = (t[id] ?? 0) + now - from; since.delete(id); }
    jisr.storage.set("total", t);
  }
  for (const id of here) if (!since.has(id)) since.set(id, now);
}
const spell = (ms) => { const m = Math.floor(ms / 60000); return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${m % 60}m`; };
jisr.plugin({
  commands: [{ name: "voicestats", description: "Opens the list", run() {
    const t = total();
    for (const [id, from] of since) t[id] = (t[id] ?? 0) + Date.now() - from;
    jisr.page("Voice Stats", Object.entries(t).sort((a, b) => b[1] - a[1]).slice(0, 50).map(([id, ms]) => `${named(id)}: ${spell(ms)}`).join("\n") || "Nobody yet. It counts from now on.");
  } }],
  events: { VOICE_STATE_UPDATE: () => void setTimeout(look, 50), VOICE_STATE_UPDATE_BATCH: () => void setTimeout(look, 50) },
  start: look,
  stop() { const t = total(); for (const [id, from] of since) t[id] = (t[id] ?? 0) + Date.now() - from; jisr.storage.set("total", t); },
});
