// @version 1.0.0
// @permissions gateway
let last = { self_mute: false, self_deaf: false, self_video: false };
function go() {
  const me = jisr.state.me()?.id, here = jisr.state.voice(me)?.channel_id;
  const open = [];
  for (const g of jisr.state.guilds()) for (const s of jisr.state.voiceInGuild(g.id)) if (s.channel_id !== here && !open.some((o) => o.channel_id === s.channel_id)) open.push(s);
  const fits = open.filter((s) => {
    const c = jisr.state.channel(s.channel_id), n = jisr.state.voiceIn(s.channel_id).length;
    return c?.type === 2 && !(c.user_limit && n >= c.user_limit);
  });
  const pick = fits[Math.floor(Math.random() * fits.length)];
  if (!pick) return jisr.toast("ما لقيت روم فيه ناس");
  jisr.send(4, { ...last, guild_id: pick.guild_id, channel_id: pick.channel_id });
  jisr.toast(`${jisr.state.channel(pick.channel_id).name} · ${jisr.state.guild(pick.guild_id)?.name ?? ""}`);
}
jisr.plugin({
  buttons: [{ id: "random", place: "account", icon: "Dice", label: "Random Voice", onPress: go }],
  commands: [{ name: "random", description: "Join a random voice channel", run: go }],
  send: { 4: (s) => void (last = { ...s }) },
});
