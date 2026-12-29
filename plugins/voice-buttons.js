// @version 3.4.0
// @restart
// @permissions gateway rest
// Equicord's VoiceButtons: message, mute and deafen on everyone in your voice channel, with its settings under the same names.
// As there, mute and deafen are only for you until "Use Server" is on. Jisr's pages draw the buttons
const arabic = !!jisr.arabic?.(), say = (ar, en) => (arabic ? ar : en);
const mine = () => jisr.state.voice(jisr.state.me()?.id);
const here = () => { const v = mine(); return v?.session_id === jisr.state.session() ? v?.channel_id ?? null : null; };
const people = () => { const room = here(); return room ? jisr.state.voiceIn(room).map((s) => s.user_id) : []; };
const isMe = (id) => id === jisr.state.me()?.id;
/** As the tooltips name somebody. */
const nameOf = (id) => {
  const u = jisr.state.user(id), handle = u?.username ? `@${u.username}` : id, how = jisr.settings.whichNameToShow;
  return how === "username" || !u?.global_name ? handle : how === "global" ? u.global_name : `${u.global_name} / ${handle}`;
};

// ---- who you muted for yourself: field 16 of the account's settings, a protobuf ----
const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const toBytes = (text) => {
  const out = [];
  let bits = 0, held = 0;
  for (const c of text) {
    const at = LETTERS.indexOf(c);
    if (at < 0) continue;
    held = ((held << 6) | at) & 0xffff;
    if ((bits += 6) >= 8) out.push((held >> (bits -= 8)) & 255);
  }
  return out;
};
const toText = (bytes) => {
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const n = (bytes[i] << 16) | ((bytes[i + 1] ?? 0) << 8) | (bytes[i + 2] ?? 0);
    out += LETTERS[n >> 18] + LETTERS[(n >> 12) & 63] + (i + 1 < bytes.length ? LETTERS[(n >> 6) & 63] : "=") + (i + 2 < bytes.length ? LETTERS[n & 63] : "=");
  }
  return out;
};
const size = (n) => { const out = []; do { out.push(n > 127 ? (n & 127) | 128 : n); n = Math.floor(n / 128); } while (n); return out; };
/** [number, its bytes as they are, what is in it] of each field. What this plugin does not know stays as it is. */
const fields = (bytes) => {
  const out = [];
  const varint = (at) => { let n = 0, by = 1; for (;;) { const b = bytes[at++]; if (b === undefined) throw new Error("cut off"); n += (b & 127) * by; by *= 128; if (b < 128) return [n, at]; } };
  for (let at = 0; at < bytes.length; ) {
    const from = at;
    let key, n;
    [key, at] = varint(at);
    const kind = key % 8;
    let inside = at;
    if (kind === 0) [n, at] = varint(at);
    else if (kind === 1) at += 8;
    else if (kind === 5) at += 4;
    else if (kind === 2) { [n, inside] = varint(at); at = inside + n; }
    else throw new Error("a kind that is not known");
    if (at > bytes.length) throw new Error("cut off");
    out.push([Math.floor(key / 8), bytes.slice(from, at), kind === 0 ? n : bytes.slice(inside, at)]);
  }
  return out;
};
const packed = (number, bytes) => [...size(number * 8 + 2), ...size(bytes.length), ...bytes];
const idBytes = (id) => { let n = BigInt(id); return Array.from({ length: 8 }, () => { const b = Number(n & 255n); n >>= 8n; return b; }); };
const AUDIO = 16, SOMEONE = 1;
const inside = (list, number) => list.filter(([n]) => n === number).at(-1)?.[2];
let ours = null; // what was just written, until Discord says it back: { from, group, sent }
const theirs = () => inside(fields(toBytes(jisr.state.settings() ?? "")), AUDIO) ?? [];
const audio = () => {
  const from = jisr.state.settings();
  if (ours && ours.from !== from) {
    // Discord says each write back in turn. One that is not the newest must not undo those after it
    const at = ours.sent.indexOf(toText(theirs()));
    ours = at < 0 || at === ours.sent.length - 1 ? null : { ...ours, from, sent: ours.sent.slice(at + 1) };
  }
  return fields(ours ? ours.group : theirs());
};
const isOf = ([number, , entry], id) => number === SOMEONE && String(inside(fields(entry), 1)) === String(id);
// Phoenix can sign in without them, as it keeps its own. Then they are asked for, once somebody is there to show
let asked = 0;
const load = () => jisr.state.loadSettings?.();
function fetchSettings() {
  if (Date.now() - asked < 30_000) return;
  asked = Date.now();
  Promise.resolve(load()).then(() => { read.from = null; jisr.redraw(); }, (err) => console.warn(`Discord's settings did not come: ${err.message}`));
}
let read = { from: null, all: new Map() };
const NOTHING = { muted: false, soundboard: false };
/** What you turned off of somebody for yourself: { muted, soundboard }. */
function forMe(user) {
  const from = jisr.state.settings();
  if (!from) fetchSettings();
  if (from !== read.from) {
    const all = new Map();
    try {
      for (const [number, , entry] of audio()) {
        const parts = number === SOMEONE ? fields(entry) : [], key = inside(parts, 1), how = inside(parts, 2);
        if (!key || !how) continue;
        const now = fields(how), off = { muted: inside(now, 1) === 1, soundboard: inside(now, 4) === 1 };
        if (off.muted || off.soundboard) all.set(String(key.reduceRight((n, b) => n * 256n + BigInt(b), 0n)), off);
      }
    } catch (err) { console.warn(`Discord's settings could not be read: ${err.message}`); }
    read = { from, all };
  }
  return read.all.get(user) ?? NOTHING;
}
/** Changes `muted` or `soundboard` or both of somebody, for you alone. */
let last = Promise.resolve();
// Each write holds everyone, so the next one waits for it. Two at once would undo each other
const change = (user, to) => { const mine = last.then(() => write(user, to)); last = mine.catch(() => {}); return mine; };
async function write(user, to) {
  // An account that has none yet is fine, but only Discord can say so
  if (!jisr.state.settings() && (await load()) === undefined) throw new Error(say("إعدادات ديسكورد ما وصلت، حدّث جسر", "Discord's settings are not here, it needs the newest Jisr"));
  // Everyone else's volume and mute goes back as it came, and so does what is not changed of this person
  const all = audio(), id = idBytes(user), old = all.find((f) => isOf(f, id));
  const gone = [3, ...("muted" in to ? [1] : []), ...("soundboard" in to ? [4, 5] : [])]; // 5 is until when the soundboard is off
  const had = fields((old && inside(fields(old[2]), 2)) ?? []), how = had.filter(([n]) => !gone.includes(n)).flatMap(([, raw]) => raw);
  const now = [...(to.muted ? [8, 1] : []), ...how, ...(had.some(([n]) => n === 2) ? [] : [0x15, 0, 0, 0xc8, 0x42]), 0x19, ...idBytes(Date.now()), ...(to.soundboard ? [0x20, 1] : [])]; // a volume of 100 for somebody who had none
  const entry = packed(SOMEONE, [9, ...id, ...packed(2, now)]);
  const group = [...all.filter((f) => f !== old).flatMap(([, raw]) => raw), ...entry];
  const res = await jisr.rest.patch("/users/@me/settings-proto/1", { settings: toText(packed(AUDIO, group)) });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  audio(); // what Discord said back while this was on its way
  ours = { from: jisr.state.settings(), group, sent: [...(ours?.sent ?? []), toText(group)].slice(-20) };
  read.from = null;
}

// ---- whose camera you turned off for yourself: Discord hears that it is off. Kept until Discord starts again ----
const cameras = new Map(); // user -> whether it is on really
const dark = (s) => { if (!s || !cameras.has(s.user_id)) return false; cameras.set(s.user_id, !!s.self_video); if (!s.self_video) return false; s.self_video = false; return true; };
const showCamera = (user, on) => { const v = jisr.state.voice(user); if (v?.channel_id) jisr.emit("VOICE_STATE_UPDATE", { ...v, self_video: on }); };
function camera(user, off) {
  if (off === cameras.has(user)) return;
  if (off) { const on = !!jisr.state.voice(user)?.self_video; cameras.set(user, on); if (on) showCamera(user, false); }
  else { const on = cameras.get(user); cameras.delete(user); if (on) showCamera(user, true); }
}
const allCameras = () => [...cameras.keys()].forEach((user) => camera(user, false));

// ---- the buttons ----
const MUTE = 1n << 22n, DEAFEN = 1n << 23n, MOVE = 1n << 24n;
/** Whether you may do that to people in `channel`. Kept until something changes, as it is asked for each person and button. */
const known = new Map();
function may(what, channel) {
  const key = `${what} ${channel}`;
  if (!known.has(key)) known.set(key, allowed(what, channel));
  return known.get(key);
}
function allowed(what, channel) {
  const c = jisr.state.channel(channel), g = c?.guild_id, roles = g && jisr.state.roles(g), me = jisr.state.me()?.id;
  if (!roles) return false;
  if (jisr.state.guild(g)?.owner_id === me) return true;
  const own = [...(roles.mine ?? [])], bits = (n) => BigInt(n ?? 0);
  let can = (roles.all ?? []).filter((r) => r.id === g || own.includes(r.id)).reduce((sum, r) => sum | bits(r.permissions), 0n);
  if (can & 8n) return true;
  const over = c.permission_overwrites ?? [], put = (list) => { can = can & ~list.reduce((n, o) => n | bits(o.deny), 0n) | list.reduce((n, o) => n | bits(o.allow), 0n); };
  put(over.filter((o) => o.id === g));
  put(over.filter((o) => o.id !== g && own.includes(o.id)));
  put(over.filter((o) => o.id === me));
  return !!(can & what);
}
/** Whether a press is for everyone in the server. */
const forAll = (user, what, v = jisr.state.voice(user)) => !!(v?.guild_id && jisr.settings.useServer && (!isMe(user) || jisr.settings.serverSelf) && may(what, v.channel_id));
const isMuted = (user, v = jisr.state.voice(user)) => !!(forAll(user, MUTE, v) ? v.mute : isMe(user) ? v?.self_mute : forMe(user).muted);
const isDeafened = (user, v = jisr.state.voice(user)) => {
  if (forAll(user, DEAFEN, v)) return !!v.deaf;
  return isMe(user) ? !!v?.self_deaf : deafForMe(user);
};
/** The soundboard tells it from a mute, as Discord keeps that. The camera is only known until Discord starts again. */
function deafForMe(user) {
  const off = forMe(user), { muteSoundboard, disableVideo } = jisr.settings;
  // With both of its settings off it is the same as mute
  return off.muted && (muteSoundboard ? off.soundboard : !disableVideo || cameras.has(user));
}
const patch = async (user, guild, body) => {
  const res = await jisr.rest.patch(`/guilds/${guild}/members/${user}`, body);
  if (!res.ok) throw new Error(res.status === 403 ? say("ما عندك الصلاحية هنا", "you may not do that here") : `HTTP ${res.status}`);
};
const busy = new Set();
const once = (what) => async ({ user }) => {
  if (busy.has(user) || isMe(user) && jisr.settings.showButtonsSelf !== "display") return;
  busy.add(user);
  try { return await what(user, jisr.state.voice(user)); }
  catch (err) { console.warn(err.message); return `${say("ما ضبطت", "It did not work")}: ${err.message}`; }
  finally { busy.delete(user); jisr.redraw(); }
};
// Discord's own mute and deafen, as its buttons beside your name do
const self = (what) => { if (!jisr.selfVoice) throw new Error(say("يحتاج آخر تحديث من جسر", "it needs the newest Jisr")); jisr.selfVoice(what); };
const mute = once(async (user, v) => {
  if (forAll(user, MUTE, v)) return patch(user, v.guild_id, { mute: !v.mute });
  if (isMe(user)) return self("mute");
  const off = !forMe(user).muted;
  // Taking the mute off somebody deafened takes all of it off, so nothing of it stays behind
  await change(user, { muted: off, ...(!off && deafForMe(user) && jisr.settings.muteSoundboard && { soundboard: false }) });
  if (!off) camera(user, false);
});
const deafen = once(async (user, v) => {
  if (forAll(user, DEAFEN, v)) return patch(user, v.guild_id, { deaf: !v.deaf });
  if (isMe(user)) return self("deafen");
  // The original goes by the mute alone, so there it unmutes who was only muted
  const off = !deafForMe(user);
  await change(user, { muted: off, ...(jisr.settings.muteSoundboard && { soundboard: off }) });
  if (jisr.settings.disableVideo) camera(user, off);
});
const chat = once(async (user) => {
  if (isMe(user)) return jisr.open("discord://-/channels/@me");
  let id = jisr.state.dms().find((c) => c.type === 1 && (c.recipient_ids ?? c.recipients?.map((r) => r.id) ?? []).includes(user))?.id;
  if (!id) {
    // Opens it, and sends nothing
    const res = await jisr.rest.post("/users/@me/channels", { recipients: [user] });
    id = res.ok ? res.json()?.id : null;
    if (!id) throw new Error(`HTTP ${res.status}`);
  }
  jisr.open(`discord://-/channels/@me/${id}`);
});
/** "Mute @friend", "Unserver Mute @friend", "Unmute yourself" */
const words = (what, ar) => (user, on, server) => say(`${on ? "فك " : ""}${ar}${server ? " السيرفر" : ""} ${isMe(user) ? "عنك" : `· ${nameOf(user)}`}`, `${on ? (server ? "Unserver " + what : "Un" + what.toLowerCase()) : (server ? "Server " : "") + what} ${isMe(user) ? "yourself" : nameOf(user)}`);
const muteWords = words("Mute", "ميوت"), deafenWords = words("Deafen", "دفن");
const place = (key, look) => ({
  place: "voice-people",
  people: () => (jisr.settings[key] ? people().filter((id) => !isMe(id) || jisr.settings.showButtonsSelf !== "hide") : []),
  each: (id) => ({ ...look(id), off: isMe(id) && jisr.settings.showButtonsSelf === "disable" }),
  right: () => jisr.settings.buttonPosition === "right",
});
// In the original's order, with the look of Linux's: the same icons on everyone, you too
const beside = [
  { id: "p-dm", label: "Message", icon: "Chat", color: "#a9aab1", onPress: chat, ...place("showChatButton", (id) => ({ label: isMe(id) ? say("افتح الخاص", "Navigate to DMs") : say(`افتح الخاص مع ${nameOf(id)}`, `Open DMs with ${nameOf(id)}`) })) },
  { id: "p-mute", label: "Mute", icon: "MicrophoneDeny", onPress: mute, on: () => people().filter((id) => isMuted(id)), ...place("showMuteButton", (id) => ({ label: muteWords(id, isMuted(id), forAll(id, MUTE)) })) },
  { id: "p-deafen", label: "Deafen", icon: "HeadphonesDeny", onPress: deafen, on: () => people().filter((id) => isDeafened(id)), ...place("showDeafenButton", (id) => ({ label: deafenWords(id, isDeafened(id), forAll(id, DEAFEN)) })) },
];
const act = (body) => async ({ user }) => {
  const v = jisr.state.voice(user);
  if (!v?.guild_id) return;
  const res = await jisr.rest.patch(`/guilds/${v.guild_id}/members/${user}`, body);
  if (!res.ok) jisr.toast(res.status === 403 ? say("ما عندك الصلاحية هنا", "You may not do that here") : `Discord: HTTP ${res.status}`);
};
let due = false;
// Once jisr.state has it, and once for all that came together
const soon = () => { if (due) return; due = true; setTimeout(() => { due = false; known.clear(); jisr.redraw(); }, 0); };
const toggle = (title, en, ar, on = true, more = {}) => ({ type: "switch", title, description: say(ar, en), default: on, ...more });
jisr.plugin({
  settings: {
    showChatButton: toggle("Show Chat Button", "Whether you want to display the chat button", "يطلع زر الخاص"),
    showMuteButton: toggle("Show Mute Button", "Whether you want to display the mute button", "يطلع زر الميوت"),
    showDeafenButton: toggle("Show Deafen Button", "Whether you want to display the deafen button", "يطلع زر الدفن"),
    muteSoundboard: toggle("Mute Soundboard", "Toggles their soundboard upon clicking deafen button.", "زر الدفن يكتم الساوندبورد حقه بعد"),
    disableVideo: toggle("Disable Video", "Toggles their video upon clicking deafen button.", "زر الدفن يخفي كاميرته بعد", true, { onChange: (on) => { if (!on) allCameras(); } }),
    useServer: toggle("Use Server", "Use server mute/deafen instead of local when you have permission.", "ميوت ودفن للسيرفر كله بدل عندك أنت بس، إذا عندك الصلاحية", false),
    serverSelf: toggle("Server Self", "Deafen / Mute yourself on the server when using mute/deafen.", "يسوي ميوت ودفن سيرفر لك أنت بعد. يحتاج Use Server", false),
    showButtonsSelf: { type: "select", title: "Show Buttons Self", description: say("الأزرار على اسمك أنت: تفتح الخاص، وتسوي لك ميوت ودفن", "Whether you want to display buttons for your own user. They open DMs, and mute or deafen yourself."), default: "display", options: [{ label: say("تطلع", "Display"), value: "display" }, { label: say("مخفية", "Hide"), value: "hide" }, { label: say("معطلة", "Disable"), value: "disable" }] },
    whichNameToShow: { type: "select", title: "Which Name To Show", description: say("الاسم اللي يطلع لما توقف على الزر", "Choose whether to show nickname or username in tooltip."), default: "both", options: [{ label: say("الاثنين", "Both"), value: "both" }, { label: say("الاسم الظاهر", "Global Name"), value: "global" }, { label: say("اليوزر", "Username"), value: "username" }] },
    buttonPosition: { type: "select", title: "Button Position", description: say("مكان الأزرار في صف الشخص", "Choose where to place voice buttons in the voice user row."), default: "left", options: [{ label: say("يسار", "Left"), value: "left" }, { label: say("يمين", "Right"), value: "right" }] },
  },
  start() {
    // A Jisr from before 0.9.5 does not know this place, until it starts again
    try { for (const b of beside) jisr.button(b); } catch (err) { console.info(`No buttons beside people yet: ${err.message}`); }
  },
  stop: allCameras,
  // Mute and deafen are beside the name. What has no button there stays in the menu
  buttons: [{ id: "disconnect", place: "user-menu", label: "Disconnect", danger: true, visible: ({ user }) => { const v = jisr.state.voice(user); return !!v?.guild_id && may(MOVE, v.channel_id); }, onPress: act({ channel_id: null }) }],
  events: {
    VOICE_STATE_UPDATE: (d) => { soon(); if (dark(d)) return d; },
    VOICE_STATE_UPDATE_BATCH: (d) => { soon(); if ((d.voice_states ?? []).map(dark).some(Boolean)) return d; },
    READY: () => { cameras.clear(); soon(); }, READY_SUPPLEMENTAL: soon, USER_SETTINGS_PROTO_UPDATE: soon,
    // What you may do there can have changed
    GUILD_UPDATE: soon, GUILD_ROLE_UPDATE: soon, CHANNEL_UPDATE: soon, GUILD_MEMBER_UPDATE: (d) => { if (isMe(d.user?.id)) soon(); },
  },
});
