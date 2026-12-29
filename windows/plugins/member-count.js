// @version 1.3.0
// @permissions gateway rest
// A green dot with who is online and a grey ring with everyone, over the member list
const counts = new Map(); // server -> [online, everyone]
let here = null, waiting = null;
const written = (n) => String(n).replace(/\B(?=(\d{3})+$)/g, ",");
const draw = () => {
  if (waiting) clearTimeout(waiting);
  waiting = null;
  jisr.redraw();
};
function keep(server, online, all) {
  if (!Number.isInteger(online) || !Number.isInteger(all)) return;
  const [a, b] = counts.get(server) ?? [];
  if (a === online && b === all) return;
  counts.set(server, [online, all]);
  if (server !== here) return;
  // A big server's numbers change all the time
  if (a === undefined) draw();
  else waiting ??= setTimeout(draw, 3000);
}
async function go(server) {
  here = server ?? null;
  draw();
  if (!here || counts.has(here)) return;
  const res = await jisr.rest.get(`/guilds/${server}?with_counts=true`);
  if (res.ok && !counts.has(server)) keep(server, res.json().approximate_presence_count, res.json().approximate_member_count);
}
jisr.plugin({
  buttons: [{ id: "counts", place: "members", items: () => (counts.get(here) ?? []).map((n, i) => ({ id: ["online", "all"][i], label: written(n) })) }],
  events: {
    GUILD_MEMBER_LIST_UPDATE: (m) => void keep(m.guild_id, m.online_count, m.member_count),
    // The two systems call it differently
    "equicord:channel-select": (m) => void go(m.guildId),
    "jisr:channel-select": (m) => void go(m.guildId),
  },
  start() {
    const open = jisr.state.active();
    if (open) go(jisr.state.channel(open)?.guild_id);
  },
});
