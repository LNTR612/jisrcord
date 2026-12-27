// @version 1.0.0
// @permissions gateway rest
jisr.plugin({
  commands: [{ name: "first", description: "Links the first message here", async run(_, { channel }) {
    const res = await jisr.rest.get(`/channels/${channel}/messages?limit=1&after=0`);
    if (!res.ok) return `Discord answered ${res.status}.`;
    const [m] = res.json();
    return m ? `⏫ https://discord.com/channels/${jisr.state.channel(channel)?.guild_id ?? "@me"}/${channel}/${m.id}` : "There are no messages here.";
  } }],
});
