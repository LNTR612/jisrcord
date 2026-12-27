// @version 1.0.0
// @permissions gateway rest
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
jisr.plugin({
  commands: [{ name: "profile", description: "<@user> opens a page about them", async run(text) {
    const id = idOf(text);
    if (!id) return "Mention someone or paste their id.";
    const res = await jisr.rest.get(`/users/${id}/profile?with_mutual_guilds=true&with_mutual_friends=true`);
    if (!res.ok) return `Discord answered ${res.status}.`;
    const p = res.json(), made = new Date(Number((BigInt(id) >> 22n) + 1420070400000n)).toISOString().slice(0, 10);
    jisr.page(p.user.global_name || p.user.username, [
      { title: "Account", text: [`@${p.user.username}`, `ID ${id}`, `Created ${made}`, p.premium_since && `Nitro since ${p.premium_since.slice(0, 10)}`, p.user_profile?.pronouns].filter(Boolean).join("\n") },
      p.user.bio || p.user_profile?.bio ? { title: "About", text: p.user_profile?.bio || p.user.bio } : null,
      { title: "Connections", text: (p.connected_accounts ?? []).map((c) => `${c.type}: ${c.name}${c.verified ? " ✓" : ""}`).join("\n") || "None shown" },
      { title: `Mutual servers (${p.mutual_guilds?.length ?? 0})`, text: (p.mutual_guilds ?? []).map((g) => jisr.state.guild(g.id)?.name ?? g.id).join("\n") || "None" },
      { title: `Mutual friends (${p.mutual_friends?.length ?? p.mutual_friends_count ?? 0})`, text: (p.mutual_friends ?? []).map((u) => u.global_name || u.username).join("\n") || "None" },
    ].filter(Boolean));
  } }],
});
