// @version 1.0.0
// @permissions gateway rest
const ACTIONS = { mute: { mute: true }, unmute: { mute: false }, deafen: { deaf: true }, undeafen: { deaf: false }, disconnect: { channel_id: null } };
jisr.plugin({
  commands: [{ name: "vc", description: "<mute|unmute|deafen|undeafen|disconnect|move #channel> everyone with you", async run(text, { args }) {
    const me = jisr.state.me().id, mine = jisr.state.voice(me);
    if (!mine?.guild_id) return "Join a server's voice channel first.";
    const to = args[0] === "move" && /\d{15,20}/.exec(text)?.[0];
    const body = to ? { channel_id: to } : ACTIONS[args[0]];
    if (!body) return "One of: mute, unmute, deafen, undeafen, disconnect, move #channel";
    const others = jisr.state.voiceIn(mine.channel_id).filter((s) => s.user_id !== me);
    let done = 0;
    for (const s of others) {
      const res = await jisr.rest.patch(`/guilds/${mine.guild_id}/members/${s.user_id}`, body);
      if (res.status === 403) return `You don't have the permission for that here (${done} done).`;
      if (res.ok) done++;
      await jisr.sleep(300);
    }
    return `${args[0]}: ${done} of ${others.length}`;
  } }],
});
