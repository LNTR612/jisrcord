// @version 1.0.0
// @permissions gateway
let target = null, last = { self_mute: false, self_deaf: false, self_video: false };
const check = () => {
  if (!target) return;
  const c = jisr.state.channel(target), n = jisr.state.voiceIn(target).length;
  if (c?.user_limit && n >= c.user_limit) return;
  jisr.send(4, { ...last, guild_id: c.guild_id, channel_id: c.id });
  jisr.toast(`فضى مكان في ${c.name}`);
  target = null;
};
const soon = () => void (target && setTimeout(check, 100)); // after `state` has taken it in
jisr.plugin({
  commands: [{ name: "wait", description: "<#channel or its name> joins when there is room. Empty stops.", run(text) {
    if (!text) return (target = null), "Not waiting.";
    const id = /\d{15,20}/.exec(text)?.[0];
    const c = jisr.state.channel(id);
    if (c?.type !== 2) return "Mention a voice channel or paste its id.";
    target = c.id;
    setTimeout(check, 0);
    return `⏳ Waiting for room in <#${c.id}>.`;
  } }],
  send: { 4: (s) => void (last = { ...s }) },
  events: { VOICE_STATE_UPDATE: soon, VOICE_STATE_UPDATE_BATCH: soon },
});
