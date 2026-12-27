// @version 1.0.0
// @permissions gateway rest
jisr.plugin({
  commands: [{ name: "members", description: "Counts this server's members", async run(_, { channel }) {
    const id = jisr.state.channel(channel)?.guild_id;
    if (!id) return "This is not a server.";
    const res = await jisr.rest.get(`/guilds/${id}?with_counts=true`);
    if (!res.ok) return `Discord answered ${res.status}.`;
    const g = res.json();
    return `👥 ${g.approximate_member_count} members · 🟢 ${g.approximate_presence_count} online`;
  } }],
});
