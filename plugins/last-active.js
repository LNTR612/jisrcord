// @version 1.0.0
// @permissions gateway
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const seen = new Map();
const note = (id, what) => {
  seen.delete(id);
  seen.set(id, { at: Date.now(), what });
  if (seen.size > 5000) seen.delete(seen.keys().next().value);
};
jisr.plugin({
  commands: [{ name: "seen", description: "<@user> shows when they were last active", run(text) {
    const id = idOf(text), s = seen.get(id);
    return !id ? "Mention someone or paste their id." : s ? `<@${id}> ${s.what} <t:${Math.floor(s.at / 1000)}:R>` : `Nothing from <@${id}> since Discord started.`;
  } }],
  events: {
    MESSAGE_CREATE: (m) => void (m.author && !(m.flags & 64) && note(m.author.id, `wrote in <#${m.channel_id}>`)),
    TYPING_START: (d) => void note(d.user_id, `was typing in <#${d.channel_id}>`),
    VOICE_STATE_UPDATE: (s) => void note(s.user_id, s.channel_id ? `was in <#${s.channel_id}>` : "left voice"),
  },
});
