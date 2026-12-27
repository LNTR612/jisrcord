// @version 1.0.0
// @permissions gateway fetch
const ID = "jisr:music";
let last = null, song = null;
const dress = (p) => ({ ...p, activities: [...(p.activities ?? []).filter((a) => a.id !== ID), song && { id: ID, name: "ListenBrainz", type: 2, flags: 0, details: song.track, state: song.artist }].filter(Boolean) });
async function look() {
  const user = jisr.settings.user?.trim();
  let now = null;
  if (user) {
    const res = await jisr.fetch(`https://api.listenbrainz.org/1/user/${encodeURIComponent(user)}/playing-now`);
    if (!res.ok) return;
    const t = res.json().payload?.listens?.[0]?.track_metadata;
    now = t ? { track: t.track_name, artist: t.artist_name } : null;
  }
  if (JSON.stringify(now) === JSON.stringify(song)) return;
  song = now;
  if (last) jisr.send(3, dress(last));
}
const safely = () => void look().catch((err) => console.warn(err));
jisr.plugin({
  settings: { user: { type: "text", title: "ListenBrainz name", description: "اسمك في ListenBrainz", default: "", onChange: safely } },
  send: { 3: (p) => ((last = p), dress(p)) },
  start() { safely(); setInterval(safely, 30000); },
  stop: () => last && song && jisr.send(3, last),
});
