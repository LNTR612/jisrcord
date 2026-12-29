// @version 3.0.0
// @default on
// @permissions gateway fetch
// The look and what is logged are those of Equicord's VoiceChannelLog
const MOST = 200, ROOMS = 50, CDN = "https://cdn.discordapp.com";
// Room -> what happened in it while you were there, oldest first. Only in memory, so it is gone when Discord starts again
const logs = new Map();
let room = null, button = null, began = 0; // when you came into the call
let open = null; // the room whose log was opened last
const ICON = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6M8 13h8M8 17h8M8 9h2"/></svg>`;
const svg = (inside, box = 24) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${box} ${box}">${inside}</svg>`;
const line = (d) => `<path d="${d}" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>`;
const RIGHT = svg('<path d="m0 8h14.2l-3.6-3.6 1.4-1.4 6 6-6 6-1.4-1.4 3.6-3.6h-14.2z" fill="#000"/>', 18);
const LEFT = svg('<path d="m3.8 8 3.6-3.6-1.4-1.4-6 6 6 6 1.4-1.4-3.6-3.6h14.2v-2z" fill="#000"/>', 18);
const GREEN = "#3f9e61", RED = "#da3e44", YELLOW = "#fdb736";
const MARKS = {
  join: { icon: RIGHT, color: GREEN }, leave: { icon: LEFT, color: RED }, move: { icon: RIGHT, color: YELLOW },
  sound: { icon: svg(line("M12 3v18M8 7v10M4 10v4M16 7v10M20 10v4")) },
  mute: { icon: "MicrophoneSlash", color: RED }, deaf: { icon: "HeadphonesSlash", color: RED },
  self_video: { icon: svg('<rect x="2" y="6" width="14" height="12" rx="2" fill="#000"/><path d="M17 9.5l5-3v11l-5-3v-5z" fill="#000"/>'), color: GREEN },
  self_stream: { icon: svg('<rect x="2" y="3" width="20" height="14" rx="2" fill="#000"/>' + line("M8 21h8M12 17v4")) },
  activity: { icon: "GameController" },
};
const PLAY = svg('<path d="M7 4.5v15l12-7.5z" fill="#000"/>'), DOWNLOAD = svg(line("M12 3v12M7 10l5 5 5-5M4 16v5h16v-5"));

const nameOf = (id) => { const u = jisr.state.user(id); return u?.global_name || u?.username || "Unknown"; };
const picture = (id) => {
  const a = jisr.state.user(id)?.avatar;
  return a ? `${CDN}/avatars/${id}/${a}.png?size=80` : `${CDN}/embed/avatars/${Number((BigInt(id) >> 22n) % 6n)}.png`;
};
const channelName = (id) => jisr.state.channel(id)?.name ?? "DM call";
const clock = (at) => { const d = new Date(at), h = d.getHours(); return `${h % 12 || 12}:${String(d.getMinutes()).padStart(2, "0")} ${h < 12 ? "AM" : "PM"}`; };
const elapsed = (ms) => {
  const min = Math.floor(ms / 60000), h = Math.floor(min / 60);
  return h ? `${h}h ${min % 60}m into the call` : min ? `${min}m into the call` : "start of call";
};
const skipped = (id) => jisr.settings.ignoreBlockedUsers && jisr.state.relationship(id) === 2;

function add(channel, user, type, text, more) {
  if (skipped(user)) return;
  const log = logs.get(channel) ?? [], at = Date.now();
  // Their name is kept too, as they may be forgotten once they are gone
  log.push({ at, user, type, text, name: more?.name || nameOf(user), since: began ? elapsed(at - began) : "", sound: more?.sound });
  if (log.length > MOST) log.shift();
  // The room something happened in last goes to the end, and the one that was quiet longest is forgotten first
  logs.delete(channel);
  logs.set(channel, log);
  if (logs.size > ROOMS) logs.delete(logs.keys().next().value);
  if (jisr.settings.toasts && user !== jisr.state.me()?.id) jisr.toast(`${log.at(-1).name}: ${text}`);
  if (open === channel) show(channel, true);
}

const soundAt = (id) => `${CDN}/soundboard-sounds/${id}`;
async function download(id) {
  try {
    const res = await jisr.fetch(soundAt(id), { base64: true });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    jisr.save(id + jisr.settings.soundboardFileType, res.base64, true);
  } catch (err) { console.warn(err.message); return `ما تحمل الصوت: ${err.message}`; }
}
function show(channel, update = false) {
  if (!update) open = channel;
  const parts = [];
  let day = "";
  for (const e of logs.get(channel) ?? []) {
    const its = new Date(e.at).toDateString();
    if (its !== day) parts.push({ line: (day = its).toUpperCase() });
    parts.push({
      image: picture(e.user), user: e.user, title: e.name, text: e.text, time: clock(e.at), since: e.since, mark: MARKS[e.type],
      actions: e.sound ? [{ icon: PLAY, onPress: () => jisr.play(soundAt(e.sound), jisr.settings.soundboardVolume) }, { icon: DOWNLOAD, onPress: () => download(e.sound) }] : [],
    });
  }
  jisr.page(`${channelName(channel)} logs`, parts.length ? parts : [{ line: "No logs to display." }], {
    key: "log", update, button: { label: "Clear logs", onPress: () => { logs.delete(channel); show(channel, true); } },
  });
}

/** You are in `now`, or in no room: the button at the top is there only while you are in one. */
function enter(now) {
  if (!now) began = 0;
  else if (!room) began = Date.now();
  room = now;
  if (!room) button?.remove(), (button = null);
  else button ??= jisr.button({ id: "log", place: "titlebar", label: "Voice Log", icon: ICON, onPress: () => show(room) });
}
/** Where you are when this is turned on, or after a new sign-in. */
function look() {
  const v = jisr.state.voice(jisr.state.me()?.id);
  enter(v?.session_id === jisr.state.session() ? v?.channel_id ?? null : null);
}
const SWITCHED = [
  ["mute", "logMuteDeafen", "Server muted", "Server unmuted"], ["deaf", "logMuteDeafen", "Server deafened", "Server undeafened"],
  ["self_video", "logVideo", "Turned on camera", "Turned off camera"], ["self_stream", "logStream", "Started screensharing", "Stopped screensharing"],
];
function saw(s) {
  const id = s.user_id, me = id === jisr.state.me()?.id;
  if (me && s.session_id !== jisr.state.session()) return; // your phone is somewhere else
  const was = jisr.state.voice(id), before = was?.channel_id ?? null, now = s.channel_id ?? null, name = s.member?.nick || s.member?.user?.global_name || s.member?.user?.username;
  if (!now && s.guild_id && was?.guild_id && s.guild_id !== was.guild_id) return; // leaving one server can be told after joining another
  const put = (channel, type, text) => add(channel, id, type, text, { name }), moves = jisr.settings.logJoinLeave && before !== now;
  if (me && before !== now) enter(now);
  if (moves) {
    if (before && (me || before === room)) put(before, now ? "move" : "leave", now ? "Moved to another channel" : "Left the channel");
    if (now && now === room) put(now, before ? "move" : "join", before ? "Moved from another channel" : "Joined the channel");
  }
  if (!was || !now || now !== room) return;
  for (const [key, setting, on, off] of SWITCHED) if (jisr.settings[setting] && !!s[key] !== !!was[key]) put(now, key, s[key] ? on : off);
}
const playing = new Map(); // activity -> who is in it
function activity(d) {
  const channel = d.location?.channel_id;
  if (!channel || channel !== room) return;
  const had = playing.get(d.application_id) ?? new Set(), has = new Set((d.participants ?? []).map((p) => p.user_id));
  has.size ? playing.set(d.application_id, has) : playing.delete(d.application_id);
  if (!jisr.settings.logActivity) return;
  for (const id of has) if (!had.has(id)) add(channel, id, "activity", "Started an activity");
  for (const id of had) if (!has.has(id)) add(channel, id, "activity", "Stopped an activity");
}
const log = (title, description) => ({ type: "switch", title, description, default: true });
jisr.plugin({
  settings: {
    logJoinLeave: log("Joins, leaves and moves", "اللي يدخلون ويطلعون وينتقلون"),
    logSoundboard: log("Soundboard", "اللي يشغلون ساوندبورد"),
    logMuteDeafen: log("Server mute and deafen", "ميوت ودفن السيرفر"),
    logVideo: log("Camera", "اللي يفتحون ويسكرون الكاميرا"),
    logStream: log("Screenshare", "اللي يبدون ويوقفون بث الشاشة"),
    logActivity: log("Activities", "اللي يبدون ويوقفون الأنشطة"),
    ignoreBlockedUsers: { type: "switch", title: "Ignore blocked users", description: "لا تسجل اللي أنت مبلكهم", default: false },
    soundboardFileType: { type: "select", title: "Soundboard file type", description: "نوع الملف لما تحمل صوت", options: [".ogg", ".mp3", ".wav"].map((value) => ({ label: value, value })), default: ".ogg" },
    soundboardVolume: { type: "slider", title: "Soundboard preview volume", description: "صوت التجربة من السجل", default: 50, min: 0, max: 100, step: 10 },
    toasts: { type: "switch", title: "Tell me too", description: "إشعار لكل شي ينكتب في السجل عن غيرك", default: false },
  },
  commands: [
    { name: "roomlog", description: "سجل الروم اللي أنت فيه، و`roomlog clear` يمسحه · What happened in your room", run(text) {
      if (!room) return "ادخل روم صوتي أول، أو اضغط على الروم بالزر اليمين";
      if (text !== "clear") return void show(room);
      logs.delete(room);
      return "انمسح";
    } },
  ],
  buttons: [{ id: "here", place: "channel-menu", label: "Room Log", visible: ({ channel }) => channel === room || logs.has(channel), onPress: ({ channel }) => show(channel) }],
  start() {
    if (jisr.storage.get("log")) jisr.storage.set("log", null); // versions before 2.0.0 kept one log of all rooms
    look();
  },
  events: {
    READY_SUPPLEMENTAL: () => void setTimeout(look, 0),
    VOICE_STATE_UPDATE: (s) => void saw(s),
    VOICE_STATE_UPDATE_BATCH: (d) => void (d.voice_states ?? []).forEach((s) => saw({ guild_id: d.guild_id, ...s })),
    VOICE_CHANNEL_EFFECT_SEND(d) {
      if (d.sound_id && d.channel_id === room && jisr.settings.logSoundboard) add(room, d.user_id, "sound", "Played a soundboard sound", { sound: String(d.sound_id) });
    },
    EMBEDDED_ACTIVITY_UPDATE_V2: (d) => void activity(d),
  },
});
