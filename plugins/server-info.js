// @version 1.0.0
// @permissions gateway rest
jisr.plugin({
  commands: [{ name: "server", description: "Opens a page about this server", async run(_, { channel }) {
    const id = jisr.state.channel(channel)?.guild_id;
    if (!id) return "This is not a server.";
    const res = await jisr.rest.get(`/guilds/${id}?with_counts=true`);
    if (!res.ok) return `Discord answered ${res.status}.`;
    const g = res.json(), made = new Date(Number((BigInt(id) >> 22n) + 1420070400000n)).toISOString().slice(0, 10);
    jisr.page(g.name, [
      { title: "Members", text: `${g.approximate_member_count ?? "?"} members, ${g.approximate_presence_count ?? "?"} online` },
      { title: "Server", text: [`ID ${id}`, `Created ${made}`, `Owner ${jisr.state.user(g.owner_id)?.username ?? g.owner_id}`, `Boosts ${g.premium_subscription_count ?? 0} (level ${g.premium_tier ?? 0})`, `${g.roles?.length ?? 0} roles, ${g.emojis?.length ?? 0} emoji, ${g.stickers?.length ?? 0} stickers`, g.vanity_url_code && `discord.gg/${g.vanity_url_code}`].filter(Boolean).join("\n") },
      { title: "Roles", text: [...(g.roles ?? [])].sort((a, b) => b.position - a.position).map((r) => r.name).join("\n") || "None" },
    ]);
  } }],
});
