// @version 1.0.0
// @default on
// @permissions gateway
const MOST = 200;
let log = []; // newest first
const since = new Map(); // user -> when they came into our channel
const clock = (at) => new Date(at).toTimeString().slice(0, 5);
const here = () => jisr.state.voice(jisr.state.me()?.id)?.channel_id ?? null;
const channelName = (id) => jisr.state.channel(id)?.name ?? "DM call";
const nameOf = (s) => {
  const u = s.member?.user ?? jisr.state.user(s.user_id);
  return s.member?.nick || u?.global_name || u?.username || s.user_id;
};
const stayed = (id) => {
  if (!since.has(id)) return "";
  const min = Math.floor((Date.now() - since.get(id)) / 60000);
  return ` (${min < 1 ? "under a minute" : min < 60 ? `${min} min` : `${Math.floor(min / 60)} h ${min % 60} min`})`;
};
const add = (channel, text) => {
  log.unshift({ at: Date.now(), channel, text });
  log.length = Math.min(log.length, MOST);
};
function saw(s) {
  const me = s.user_id === jisr.state.me()?.id;
  if (me && s.session_id !== jisr.state.session()) return; // your phone is somewhere else
  const before = jisr.state.voice(s.user_id)?.channel_id ?? null, now = s.channel_id ?? null;
  if (before === now) return; // a mute or a camera
  if (me) {
    since.clear();
    if (now) add(now, `➡️ You joined ${channelName(now)}`);
    return;
  }
  const ours = here();
  if (!ours) return;
  if (now === ours) {
    since.set(s.user_id, Date.now());
    add(ours, `🟢 ${nameOf(s)} joined${before ? ` from ${channelName(before)}` : ""}`);
  } else if (before === ours) {
    add(ours, now ? `🔀 ${nameOf(s)} moved to ${channelName(now)}${stayed(s.user_id)}` : `🔴 ${nameOf(s)} left${stayed(s.user_id)}`);
    since.delete(s.user_id);
  }
}
const open = () => {
  const parts = [];
  for (const e of log) {
    if (parts.at(-1)?.channel !== e.channel) parts.push({ channel: e.channel, title: channelName(e.channel), lines: [] });
    parts.at(-1).lines.push(`${clock(e.at)}  ${e.text}`);
  }
  jisr.page("Voice Log", parts.length ? parts.map((p) => ({ title: p.title, text: p.lines.join("\n") })) : "Join a voice channel, and who comes and goes shows here.");
};
jisr.plugin({
  buttons: [
    {
      id: "log",
      place: "titlebar",
      label: "Voice Log",
      icon: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6M8 13h8M8 17h8M8 9h2"/></svg>`,
      onPress: open,
    },
  ],
  events: {
    VOICE_STATE_UPDATE: (s) => void saw(s),
    VOICE_STATE_UPDATE_BATCH: (d) => void (d.voice_states ?? []).forEach((s) => saw({ guild_id: d.guild_id, ...s })),
  },
});
