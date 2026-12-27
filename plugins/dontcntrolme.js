// @version 1.0.0
// @default on
// @permissions gateway rest
const BUDGET = 5, WINDOW = 30000; // a fight with a moderator must not turn into spam
const used = { fix: [], back: [] };
const spend = (kind) => {
  used[kind] = used[kind].filter((t) => Date.now() - t < WINDOW);
  return used[kind].length < BUDGET && !!used[kind].push(Date.now());
};
const wait = () => jisr.sleep(Math.min(2, Math.max(0.5, Number(jisr.settings.delay) || 1)) * 1000);

let last = null; // the voice state Phoenix last sent: where the user wants to be, and their own buttons
let lastAt = 0;
let trip = null; // { guild, channel, lost } while going back
let server = {}; // what is imposed on us now
let fixing = false;
const refused = new Set(); // "guild:mute" that Discord said no to

async function fix(guild) {
  if (fixing) return;
  fixing = true;
  try {
    for (;;) {
      await wait();
      const key = ["mute", "deaf"].find((k) => server[k] && jisr.settings[k === "mute" ? "unmute" : "undeafen"] && !refused.has(`${guild}:${k}`));
      if (!key || server.guild !== guild) return;
      if (!spend("fix")) {
        await jisr.sleep(5000);
        continue;
      }
      const res = await jisr.rest.patch(`/guilds/${guild}/members/${jisr.state.me().id}`, { [key]: false });
      if (res.ok) server[key] = false;
      else {
        // Without the permission it can never work, so it is not tried again until this mute is lifted
        refused.add(`${guild}:${key}`);
        jisr.toast(res.status === 403 ? `ما عندك صلاحية تفك ${key === "mute" ? "الميوت" : "الدفن"} في هذا السيرفر` : `Discord: HTTP ${res.status}`);
      }
    }
  } finally {
    fixing = false;
  }
}

async function goBack(to) {
  trip = to;
  await wait();
  if (trip !== to) return;
  jisr.send(4, { ...last, guild_id: to.guild, channel_id: to.channel });
  await jisr.sleep(4000);
  if (trip !== to) return;
  trip = null;
  jisr.toast("ما قدرت أرجعك للروم، ممكن يكون مقفل أو ممتلئ");
  // Phoenix never saw the disconnect, so it hears about it now
  if (to.lost) jisr.emit("VOICE_STATE_UPDATE", to.lost);
}

function own(s) {
  if (s.user_id !== jisr.state.me()?.id) return;
  const before = jisr.state.voice(s.user_id);
  if (s.session_id !== jisr.state.session()) return; // voice on another device is left alone
  if (s.channel_id) {
    if (trip && s.channel_id === trip.channel) trip = null;
    server = { guild: s.guild_id, mute: !!s.mute, deaf: !!s.deaf };
    for (const k of ["mute", "deaf"]) if (!server[k]) refused.delete(`${s.guild_id}:${k}`);
    if (s.guild_id && (server.mute || server.deaf)) fix(s.guild_id);
    const pin = jisr.storage.get("pin");
    const byUs = Date.now() - lastAt < 1000 && last?.channel_id === s.channel_id;
    if (pin && !trip && !byUs && before?.channel_id === pin.channel && s.channel_id !== pin.channel) {
      if (spend("back")) goBack({ ...pin });
      else jisr.toast("نقلوك مرات كثيرة، وقفت الرجوع التلقائي");
    }
    return;
  }
  // A disconnect. If Phoenix still wants to be in a channel, somebody else did it.
  if (!jisr.settings.rejoin || !last?.channel_id || !last.guild_id || (s.guild_id && s.guild_id !== last.guild_id)) return;
  if (trip?.lost) return false;
  if (!spend("back")) return void jisr.toast("انفصلت مرات كثيرة، وقفت الرجوع التلقائي");
  const pin = jisr.storage.get("pin");
  const channel = pin && pin.guild === last.guild_id ? pin.channel : before?.channel_id ?? last.channel_id;
  goBack({ guild: last.guild_id, channel, lost: s, at: Date.now() });
  return false;
}

jisr.plugin({
  settings: {
    unmute: { type: "switch", title: "Undo server mute", description: "يحتاج صلاحية Mute Members", default: true },
    undeafen: { type: "switch", title: "Undo server deafen", description: "يحتاج صلاحية Deafen Members", default: true },
    rejoin: { type: "switch", title: "Rejoin", description: "يرجعك إذا أحد فصلك من الروم", default: true },
    delay: { type: "slider", title: "Delay (seconds)", description: "الانتظار قبل كل حركة", min: 0.5, max: 2, step: 0.1, default: 1 },
  },
  commands: [
    {
      name: "pin",
      description: "Pin yourself to the voice channel you are in",
      run() {
        const v = jisr.state.voice(jisr.state.me()?.id);
        if (!v?.guild_id) return "Join a server's voice channel first.";
        jisr.storage.set("pin", { guild: v.guild_id, channel: v.channel_id });
        return `📌 Pinned to <#${v.channel_id}>. If you are moved, you go back.`;
      },
    },
    { name: "unpin", description: "Stop pinning", run: () => (jisr.storage.set("pin", null), "📌 Unpinned.") },
  ],
  send: {
    4(s) {
      // Phoenix hangs up by itself when its audio connection drops. Right after a disconnect that isn't the user.
      if (!s.channel_id && trip?.lost && Date.now() - trip.at < 1000) return false;
      if (trip && s.channel_id !== trip.channel) trip = null;
      last = { ...s };
      lastAt = Date.now();
    },
  },
  events: {
    VOICE_STATE_UPDATE: own,
    VOICE_STATE_UPDATE_BATCH(d) {
      const kept = (d.voice_states ?? []).filter((s) => own({ ...s, guild_id: s.guild_id ?? d.guild_id }) !== false);
      if (kept.length !== d.voice_states?.length) return { ...d, voice_states: kept };
    },
  },
});
