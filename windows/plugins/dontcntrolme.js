// @version 1.3.0
// @default on
// @permissions gateway rest
const BUDGET = 10, WINDOW = 30000; // how often a mute is undone before it waits a little
let used = [];
const spend = () => {
  used = used.filter((t) => Date.now() - t < WINDOW);
  return used.length < BUDGET && !!used.push(Date.now());
};
const wait = async () => {
  const s = Math.min(2, Number(jisr.settings.delay) || 0);
  if (s > 0) await jisr.sleep(s * 1000);
};

let last = null; // the voice state Phoenix last sent: where the user wants to be, and their own buttons
let lastAt = 0;
let trip = null; // { guild, channel, lost } while going back
let server = {}; // what is imposed on us now
let fixing = false;
const refused = new Set(); // "guild:mute" that Discord said no to

const WANTS = { mute: "unmute", deaf: "undeafen" };
const undo = (guild, keys) => jisr.rest.patch(`/guilds/${guild}/members/${jisr.state.me().id}`, Object.fromEntries(keys.map((k) => [k, false])));
async function fix(guild) {
  if (fixing) return;
  fixing = true;
  try {
    for (;;) {
      await wait();
      const keys = Object.keys(WANTS).filter((k) => server[k] && jisr.settings[WANTS[k]] && !refused.has(`${guild}:${k}`));
      if (!keys.length || server.guild !== guild) return;
      if (!spend()) {
        await jisr.sleep(3000);
        continue;
      }
      // Both at once. If that is refused, one of them may still be allowed
      let res = await undo(guild, keys);
      if (res.ok) {
        for (const k of keys) server[k] = false;
        continue;
      }
      for (const k of keys) {
        if (keys.length > 1) res = await undo(guild, [k]);
        if (res.ok) {
          server[k] = false;
          continue;
        }
        // Without the permission it can never work, so it is not tried again until this mute is lifted
        refused.add(`${guild}:${k}`);
        jisr.toast(res.status === 403 ? `ما عندك صلاحية تفك ${k === "mute" ? "الميوت" : "الدفن"} في هذا السيرفر` : `Discord: HTTP ${res.status}`);
      }
    }
  } finally {
    fixing = false;
  }
}

// Going back never stops, however often somebody throws us out. The first ten in a row go at once, and then one a
// second: Discord closes the connection of who sends more than 120 things a minute, and nothing would go back then
let turns = [];
async function turn() {
  for (;;) {
    const now = Date.now();
    turns = turns.filter((t) => now - t < 10000);
    const left = turns.length < 10 ? 0 : turns.at(-1) + 1000 - now;
    if (left <= 0) return void turns.push(now);
    await jisr.sleep(left);
  }
}
let wake = () => {};
const pause = (ms) => new Promise((done) => { wake = done; setTimeout(done, ms); });
// Phoenix never saw the disconnect, so it hears about it once we stay out for longer
const tell = (to) => {
  if (!to.lost || to.told) return;
  to.told = true;
  to.at = Date.now();
  jisr.emit("VOICE_STATE_UPDATE", to.lost);
};
async function goBack(to) {
  trip = to;
  to.pinned = jisr.storage.get("pin")?.channel === to.channel;
  await wait();
  for (let tries = 0; trip === to; tries++) {
    await turn();
    if (trip !== to) return;
    try { jisr.send(4, { ...last, guild_id: to.guild, channel_id: to.channel }); } catch (err) { console.warn(err.message); } // the connection is away for a moment
    await pause(to.pinned ? Math.min(30000, 4000 * 2 ** Math.max(0, tries - 2)) : 4000);
    if (trip !== to) return;
    // Thrown out again on the way there
    if (to.again) {
      to.again = false;
      tries = -1;
      continue;
    }
    if (!to.pinned) break;
    if (!to.warned) jisr.toast("الروم مقفل أو ممتلئ. بحاول كل شوي لين أدخل، وفك التثبيت إذا تبي أوقف");
    to.warned = true;
    tell(to);
  }
  if (trip !== to) return;
  trip = null;
  jisr.toast("ما قدرت أرجعك للروم، ممكن يكون مقفل أو ممتلئ");
  tell(to);
}

function own(s) {
  if (s.user_id !== jisr.state.me()?.id) return;
  const before = jisr.state.voice(s.user_id);
  if (s.session_id !== jisr.state.session()) return; // voice on another device is left alone
  if (s.channel_id) {
    if (trip && s.channel_id === trip.channel) (trip = null, wake());
    // Moved somewhere else on the way back
    else if (trip?.pinned) (trip.again = true, wake());
    server = { guild: s.guild_id, mute: !!s.mute, deaf: !!s.deaf };
    for (const k of ["mute", "deaf"]) if (!server[k]) refused.delete(`${s.guild_id}:${k}`);
    if (s.guild_id && (server.mute || server.deaf)) fix(s.guild_id);
    const pin = jisr.storage.get("pin");
    const byUs = Date.now() - lastAt < 1000 && last?.channel_id === s.channel_id;
    if (pin?.guild === s.guild_id && !trip && !byUs && before?.channel_id && before.channel_id !== s.channel_id && s.channel_id !== pin.channel) {
      goBack({ ...pin });
    }
    return;
  }
  // A disconnect. If Phoenix still wants to be in a channel, somebody else did it.
  if (!jisr.settings.rejoin || !last?.channel_id || !last.guild_id || (s.guild_id && s.guild_id !== last.guild_id)) return;
  if (trip) {
    Object.assign(trip, { again: true, at: Date.now() });
    // Told already, so this one is nothing new to Phoenix
    trip.lost ??= s;
    wake();
    return false;
  }
  const pin = jisr.storage.get("pin");
  const channel = pin && pin.guild === last.guild_id ? pin.channel : before?.channel_id ?? last.channel_id;
  goBack({ guild: last.guild_id, channel, lost: s, at: Date.now() });
  return false;
}

const VOICE = [2, 13];
const pinned = () => jisr.storage.get("pin")?.channel;
function pinTo(id) {
  const c = jisr.state.channel(id), v = jisr.state.voice(jisr.state.me()?.id);
  jisr.storage.set("pin", { guild: c.guild_id, channel: id });
  jisr.toast(`📌 تثبّت في ${c.name}`);
  if (v?.channel_id === id) return;
  last = { self_mute: false, self_deaf: false, self_video: false, ...last, guild_id: c.guild_id, channel_id: id };
  lastAt = Date.now();
  jisr.send(4, last);
}
jisr.plugin({
  buttons: [
    { id: "pin", place: "channel-menu", icon: "Pin", label: "Pin to room", visible: ({ channel }) => VOICE.includes(jisr.state.channel(channel)?.type) && pinned() !== channel, onPress: ({ channel }) => pinTo(channel) },
    { id: "unpin", place: "channel-menu", icon: "Pin", label: "Unpin from room", danger: true, visible: ({ channel }) => pinned() === channel, onPress() { const to = trip; jisr.storage.set("pin", null); if (to?.pinned) (trip = null, wake(), tell(to)); jisr.toast("📌 انفك التثبيت"); } },
  ],
  settings: {
    unmute: { type: "switch", title: "Undo server mute", description: "يحتاج صلاحية Mute Members", default: true },
    undeafen: { type: "switch", title: "Undo server deafen", description: "يحتاج صلاحية Deafen Members", default: true },
    rejoin: { type: "switch", title: "Rejoin", description: "يرجعك إذا أحد فصلك من الروم", default: true },
    delay: { type: "slider", title: "Delay (seconds)", description: "الانتظار قبل كل حركة. صفر يعني على طول", min: 0, max: 2, step: 0.1, default: 0 },
  },
  send: {
    4(s) {
      // Phoenix hangs up by itself when its audio connection drops. Right after a disconnect that isn't the user.
      if (!s.channel_id && trip?.lost && Date.now() - trip.at < 1000) return false;
      if (trip && s.channel_id !== trip.channel) trip = null;
      last = { ...s };
      lastAt = Date.now();
    },
  },
  start() {
    // Turned on in the middle of a call: Phoenix says where it is only when that changes
    const v = jisr.state.voice(jisr.state.me()?.id);
    if (v?.channel_id && v.session_id === jisr.state.session()) last ??= { guild_id: v.guild_id ?? null, channel_id: v.channel_id, self_mute: !!v.self_mute, self_deaf: !!v.self_deaf, self_video: false };
  },
  events: {
    VOICE_STATE_UPDATE: own,
    VOICE_STATE_UPDATE_BATCH(d) {
      const kept = (d.voice_states ?? []).filter((s) => own({ ...s, guild_id: s.guild_id ?? d.guild_id }) !== false);
      if (kept.length !== d.voice_states?.length) return { ...d, voice_states: kept };
    },
  },
});
