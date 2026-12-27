// @version 1.0.0
// @permissions gateway
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
jisr.plugin({
  commands: [{ name: "where", description: "<@user> shows their voice channel", run(text) {
    const id = idOf(text);
    if (!id) return "Mention someone or paste their id.";
    const v = jisr.state.voice(id);
    if (!v) return `<@${id}> is not in a voice channel you can see.`;
    const others = jisr.state.voiceIn(v.channel_id).filter((s) => s.user_id !== id).map((s) => `<@${s.user_id}>`);
    const flags = [(v.self_mute || v.mute) && "muted", (v.self_deaf || v.deaf) && "deafened", v.self_stream && "streaming", v.self_video && "on camera"].filter(Boolean);
    return `<@${id}> is in <#${v.channel_id}>${jisr.state.guild(v.guild_id) ? ` · ${jisr.state.guild(v.guild_id).name}` : ""}${flags.length ? ` (${flags.join(", ")})` : ""}\n${others.length ? `With ${others.slice(0, 25).join(" ")}` : "Alone"}`;
  } }],
});
