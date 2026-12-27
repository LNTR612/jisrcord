// @version 1.0.0
// @permissions gateway rest
jisr.plugin({
  commands: [{ name: "invites", description: "<pause|resume> this server's invites", async run(text, { channel }) {
    const id = jisr.state.channel(channel)?.guild_id;
    if (!id) return "This is not a server.";
    if (!["pause", "resume"].includes(text)) return "Write `invites pause` or `invites resume`.";
    const now = await jisr.rest.get(`/guilds/${id}`);
    if (!now.ok) return `Discord answered ${now.status}.`;
    const features = now.json().features.filter((f) => f !== "INVITES_DISABLED");
    if (text === "pause") features.push("INVITES_DISABLED");
    const res = await jisr.rest.patch(`/guilds/${id}`, { features });
    return res.ok ? `Invites ${text === "pause" ? "paused" : "resumed"}.` : res.status === 403 ? "You don't have the permission for that here." : `Discord answered ${res.status}.`;
  } }],
});
