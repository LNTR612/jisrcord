// @version 1.4.0
// @permissions gateway rest
const ACTIONS = { mute: { mute: true }, unmute: { mute: false }, deafen: { deaf: true }, undeafen: { deaf: false }, disconnect: { channel_id: null } };
const others = (channel) => jisr.state.voiceIn(channel).filter((s) => s.user_id !== jisr.state.me().id);
/** Changes everyone in `channel` but you, several at a time. Answers what happened. */
async function all(name, channel, body = ACTIONS[name]) {
  const guild = jisr.state.channel(channel)?.guild_id, people = others(channel);
  if (!people.length) return "Nobody else is there.";
  // Those who are muted already need no request
  const left = people.filter((s) => !["mute", "deaf"].some((k) => k in body && !!s[k] === body[k]));
  let done = people.length - left.length, denied = false, free = 0;
  let sent = 0;
  const { waitAfter, waitSeconds } = jisr.settings;
  const work = async () => {
    while (left.length && !denied) {
      // So many at a time, then a rest, as Discord limits these
      if (sent && sent % waitAfter === 0) free = Math.max(free, Date.now() + waitSeconds * 1000);
      sent++;
      const s = left.shift();
      if (free > Date.now()) await jisr.sleep(free - Date.now());
      const res = await jisr.rest.patch(`/guilds/${guild}/members/${s.user_id}`, body);
      if (res.status === 403) denied = true;
      if (res.ok) done++;
      // Discord says how many more it takes for now, and when it takes more again
      if (res.headers["x-ratelimit-remaining"] === "0") free = Math.max(free, Date.now() + Number(res.headers["x-ratelimit-reset-after"] ?? 1) * 1000);
    }
  };
  await Promise.all(Array.from({ length: Math.min(5, left.length) }, work));
  return denied ? `You don't have the permission for that here (${done} done).` : `${name}: ${done} of ${people.length}`;
}
const row = (id, label, danger) => ({ id, label, danger, onPress: async ({ channel }) => jisr.toast(await all(id, channel)) });
const mine = () => jisr.state.voice(jisr.state.me()?.id)?.channel_id;
jisr.plugin({
  settings: {
    waitAfter: { type: "slider", title: "Wait After", description: "Amount of API actions to perform before waiting (to avoid rate limits)", min: 1, max: 20, step: 1, default: 5 },
    waitSeconds: { type: "slider", title: "Wait Seconds", description: "Time to wait between each action (in seconds)", min: 0, max: 10, step: 0.5, default: 0 },
  },
  buttons: [
    {
      id: "tools", place: "channel-menu", label: "Voice Tools",
      visible: ({ channel }) => [2, 13].includes(jisr.state.channel(channel)?.type) && others(channel).length > 0,
      items: [
        // Only written in the message box. The user sends it
        { id: "mention", label: "Mention all", onPress: ({ channel }) => jisr.write(others(channel).map((s) => `<@${s.user_id}>`).join(" ") + " ") },
        row("mute", "Mute all"), row("unmute", "Unmute all"), row("deafen", "Deafen all"), row("undeafen", "Undeafen all"), row("disconnect", "Disconnect all", true),
      ],
    },
    {
      id: "bring", place: "channel-menu", label: "Move my channel here",
      visible({ channel }) {
        const from = mine();
        return !!from && from !== channel && [2, 13].includes(jisr.state.channel(channel)?.type) && jisr.state.channel(from)?.guild_id === jisr.state.channel(channel).guild_id && others(from).length > 0;
      },
      onPress: async ({ channel }) => jisr.toast(await all("move", mine(), { channel_id: channel })),
    },
  ],
});
