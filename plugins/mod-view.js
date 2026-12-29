// @version 1.0.0
// @permissions gateway rest
const BITS = { Administrator: 3, "Manage Server": 5, "Manage Roles": 28, "Manage Channels": 4, "Kick Members": 1, "Ban Members": 2, "Timeout Members": 40, "Manage Messages": 13, "Manage Nicknames": 27, "Mute Members": 22, "Deafen Members": 23, "Move Members": 24, "Mention Everyone": 17, "View Audit Log": 7, "Manage Webhooks": 29, "Manage Expressions": 30, "Manage Events": 33 };
const here = () => jisr.state.channel(jisr.state.active() ?? "")?.guild_id;
const pad = (n) => String(n).padStart(2, "0");
function date(at) {
  const d = new Date(at), days = Math.floor((Date.now() - d) / 864e5);
  const ago = days < 0 ? "" : days < 1 ? " (اليوم)" : days < 60 ? ` (قبل ${days} يوم)` : days < 730 ? ` (قبل ${Math.floor(days / 30)} شهر)` : ` (قبل ${Math.floor(days / 365)} سنة)`;
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}${ago}`;
}
async function open({ user }) {
  const guild = here();
  const [p, s] = await Promise.all([jisr.rest.get(`/users/${user}/profile?with_mutual_guilds=false&with_mutual_friends=false&guild_id=${guild}`), jisr.rest.get(`/guilds/${guild}`)]);
  if (!p.ok || !s.ok) return jisr.toast(`Discord: HTTP ${p.ok ? s.status : p.status}`);
  const { user: u, guild_member: m } = p.json(), server = s.json();
  if (!m) return jisr.toast("مو موجود في هالسيرفر");
  const roles = server.roles.filter((r) => m.roles.includes(r.id)).sort((a, b) => b.position - a.position);
  const held = server.roles.filter((r) => r.id === guild || m.roles.includes(r.id)).reduce((all, r) => all | BigInt(r.permissions), 0n);
  const owner = server.owner_id === user, all = owner || !!(held & 8n), out = m.communication_disabled_until;
  jisr.page(`Mod View · ${server.name}`, [
    { title: m.nick || u.global_name || u.username, text: `${u.username} (${u.id})${u.bot ? " · bot" : ""}` },
    { title: "Account created", text: date(Number((BigInt(u.id) >> 22n) + 1420070400000n)) },
    ...(m.joined_at ? [{ title: "Joined server", text: date(m.joined_at) }] : []),
    ...(m.premium_since ? [{ title: "Boosting since", text: date(m.premium_since) }] : []),
    ...(Date.parse(out) > Date.now() ? [{ title: "Timed out until", text: date(out) }] : []),
    { title: `Roles (${roles.length})`, text: roles.map((r) => r.name).join(", ") || "No roles" },
    { title: "Moderation permissions", text: owner ? "Server owner, every permission" : Object.entries(BITS).filter(([, b]) => all || held & (1n << BigInt(b))).map(([n]) => n).join(", ") || "None" },
  ]);
}
jisr.plugin({ buttons: [{ id: "view", place: "user-menu", label: "Mod view", visible: () => !!here(), onPress: open }] });
