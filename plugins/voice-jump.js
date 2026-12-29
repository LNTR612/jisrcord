// @version 1.0.0
// @permissions gateway
const mine = () => jisr.state.voice(jisr.state.me()?.id);
const full = (c) => c?.user_limit > 0 && jisr.state.voiceIn(c.id).length >= c.user_limit;
let flags = { self_mute: false, self_deaf: false, self_video: false }, waiting = null; // { channel, join }
function join(channel, pressed) {
  const c = jisr.state.channel(channel);
  if (!c) return;
  // From outside voice, Discord connects by itself only when the channel is opened in it
  if (!mine() && pressed) return jisr.open(`discord://-/channels/${c.guild_id}/${c.id}`);
  jisr.send(4, { ...flags, guild_id: c.guild_id, channel_id: c.id });
}
function check() {
  const c = waiting && jisr.state.channel(waiting.channel);
  if (!c) return void (waiting = null);
  if (mine()?.channel_id === c.id) return void (waiting = null);
  if (full(c)) return;
  const now = waiting;
  waiting = null;
  jisr.toast(now.join ? `💺 فضى مكان في ${c.name}، جاري الدخول` : `💺 فضى مكان في ${c.name}`);
  if (now.join) join(c.id);
}
const soon = () => void (waiting && setTimeout(check, 50)); // after `state` has taken it in
jisr.plugin({
  buttons: [
    { id: "join", place: "user-menu", label: "Join voice channel", rows({ user }) {
      const v = jisr.state.voice(user), c = v && jisr.state.channel(v.channel_id);
      return c?.guild_id && user !== jisr.state.me()?.id && mine()?.channel_id !== v.channel_id ? { label: `Join ${c.name}` } : null;
    }, onPress: ({ user }) => join(jisr.state.voice(user)?.channel_id, true) },
    { id: "wait", place: "channel-menu", label: "Wait for a seat", visible: ({ channel }) => waiting?.channel !== channel && mine()?.channel_id !== channel && full(jisr.state.channel(channel)), items: [
      { id: "tell", label: "Tell me", onPress: ({ channel }) => ((waiting = { channel, join: false }), jisr.toast("أعلمك أول ما يفضى مكان")) },
      { id: "in", label: "Join right away", onPress: ({ channel }) => ((waiting = { channel, join: true }), jisr.toast("أدخلك أول ما يفضى مكان")) },
    ] },
    { id: "stop", place: "channel-menu", label: "Stop waiting", visible: ({ channel }) => waiting?.channel === channel, onPress: () => void (waiting = null) },
  ],
  send: { 4: (s) => void (flags = { self_mute: !!s.self_mute, self_deaf: !!s.self_deaf, self_video: false }) },
  events: { VOICE_STATE_UPDATE: soon, VOICE_STATE_UPDATE_BATCH: soon, CHANNEL_UPDATE: soon, CHANNEL_DELETE: soon },
});
