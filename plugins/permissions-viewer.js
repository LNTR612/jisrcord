// @version 1.0.0
// @permissions gateway rest
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const BITS = { "Create Invite": 0, "Kick Members": 1, "Ban Members": 2, Administrator: 3, "Manage Channels": 4, "Manage Server": 5, "View Audit Log": 7, "Priority Speaker": 8, "Manage Messages": 13, "Mention Everyone": 17, "Mute Members": 22, "Deafen Members": 23, "Move Members": 24, "Change Nickname": 26, "Manage Nicknames": 27, "Manage Roles": 28, "Manage Webhooks": 29, "Manage Expressions": 30, "Manage Events": 33, "Manage Threads": 34, "Timeout Members": 40 };
jisr.plugin({
  commands: [{ name: "perms", description: "[@user] opens their roles and permissions here", async run(text, { channel }) {
    const guild = jisr.state.channel(channel)?.guild_id, id = idOf(text) ?? jisr.state.me().id;
    if (!guild) return "This is not a server.";
    const [member, server] = await Promise.all([jisr.rest.get(`/guilds/${guild}/members/${id}`), jisr.rest.get(`/guilds/${guild}`)]);
    if (!member.ok || !server.ok) return `Discord answered ${member.ok ? server.status : member.status}.`;
    const m = member.json(), g = server.json();
    const roles = g.roles.filter((r) => r.id === guild || m.roles.includes(r.id)).sort((a, b) => b.position - a.position);
    const bits = roles.reduce((all, r) => all | BigInt(r.permissions), 0n), owner = g.owner_id === id;
    const every = owner || !!(bits & 8n);
    jisr.page(m.nick || m.user.global_name || m.user.username, [
      { title: "Roles", text: roles.filter((r) => r.id !== guild).map((r) => r.name).join("\n") || "None" },
      { title: "Permissions", text: every ? `${owner ? "Owner" : "Administrator"}: everything` : Object.entries(BITS).filter(([, b]) => bits & (1n << BigInt(b))).map(([n]) => n).join("\n") || "Only the basics" },
    ]);
  } }],
});
