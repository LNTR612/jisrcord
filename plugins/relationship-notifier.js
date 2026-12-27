// @version 1.0.0
// @permissions gateway requests
const mine = new Map(); // what the user just did themself, so it isn't reported
const did = (id) => mine.set(id, Date.now());
const byMe = (id) => Date.now() - (mine.get(id) ?? 0) < 10000;
const name = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const last = (path) => path.split("/").pop();
function check() {
  const me = jisr.state.me()?.id;
  if (!me) return;
  const old = jisr.storage.get(me);
  const friends = Object.fromEntries(Object.entries(jisr.state.relationships()).filter(([, t]) => t === 1).map(([id]) => [id, name(id)]));
  const guilds = Object.fromEntries(jisr.state.guilds().map((g) => [g.id, g.name]));
  if (old) {
    for (const id in old.friends) if (!friends[id] && !byMe(id)) jisr.toast(`💔 ${old.friends[id]} مو صديقك الحين`);
    for (const id in old.guilds) if (!guilds[id] && !byMe(id)) jisr.toast(`🚪 ما عدت في سيرفر ${old.guilds[id]}`);
  }
  jisr.storage.set(me, { friends, guilds });
}
const soon = () => void setTimeout(check, 200); // after `state` has taken the event in
jisr.plugin({
  requests: { "DELETE /users/@me/relationships/*": (r) => did(last(r.path)), "PUT /users/@me/relationships/*": (r) => did(last(r.path)), "DELETE /users/@me/guilds/*": (r) => did(last(r.path)) },
  events: { READY_SUPPLEMENTAL: () => void setTimeout(check, 5000), RELATIONSHIP_ADD: soon, RELATIONSHIP_REMOVE: soon, GUILD_CREATE: soon, GUILD_DELETE: (g) => (g.unavailable ? undefined : soon()) },
});
