// @version 1.0.0
// @permissions gateway
let target = null;
let last = { self_mute: false, self_deaf: false, self_video: false };
const go = (s) => {
  const here = jisr.state.voice(jisr.state.me()?.id)?.channel_id;
  if (s.user_id !== target || here === s.channel_id) return;
  if (!s.channel_id) return void (jisr.settings.leave && here && jisr.send(4, { ...last, guild_id: null, channel_id: null }));
  if (!here && jisr.settings.onlyInVoice) return;
  jisr.send(4, { ...last, guild_id: s.guild_id ?? null, channel_id: s.channel_id });
};
jisr.plugin({
  settings: {
    onlyInVoice: { type: "switch", title: "Only while you are in voice", description: "الدخول وأنت مو في روم تجريبي", default: true },
    leave: { type: "switch", title: "Leave when they leave", description: "", default: false },
  },
  commands: [
    { name: "follow", description: "<@user or id> follows them in voice", run(text) {
      const id = /\d{15,20}/.exec(text)?.[0];
      if (!id) return "Mention someone or paste their id.";
      target = id;
      const now = jisr.state.voice(id);
      if (now) go(now);
      return `👣 Following <@${id}>.`;
    } },
    { name: "unfollow", description: "Stop following", run: () => ((target = null), "👣 Stopped.") },
  ],
  send: { 4: (s) => void (last = { ...s }) },
  events: { VOICE_STATE_UPDATE: (s) => void go(s), VOICE_STATE_UPDATE_BATCH: (d) => void d.voice_states?.forEach((s) => go({ guild_id: d.guild_id, ...s })) },
});
