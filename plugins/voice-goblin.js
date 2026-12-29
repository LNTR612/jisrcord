// @version 1.0.2
// @permissions gateway rest
const MAX = 10; // people on the list
const listed = jisr.storage.get("listed") ?? {}; // user -> name
const places = new Map(); // user -> { guild, channel }, for those on the list
const dms = new Map();
const warned = new Set(); // people whose DM wouldn't open
let queue = Promise.resolve();
const ICON = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 2a7 7 0 0 0-7 7v5l-2 3v1h18v-1l-2-3V9a7 7 0 0 0-7-7Z"/><path d="M9 20h6a3 3 0 0 1-6 0Z"/></svg>`;

const isMe = (user) => user === jisr.state.me()?.id;
const nameOf = (user) => listed[user] || jisr.state.user(user)?.global_name || jisr.state.user(user)?.username || user;
const roomName = (p) => jisr.state.channel(p.channel)?.name ?? p.channel;
const serverName = (p) => jisr.state.guild(p.guild)?.name ?? p.guild;
const link = (p) => `https://discord.com/channels/${p.guild}/${p.channel}`;
const save = () => jisr.storage.set("listed", listed);
// Names come from other people, so they must not turn into formatting, links or mentions
const safe = (text) => String(text).replace(/[\\*_~`|<>[\]()#@:]/g, "\\$&");
const TITLE = { join: (n) => `🟢 ${n} joined voice`, move: (n) => `🔁 ${n} switched channels`, leave: (n) => `🔴 ${n} left voice` };

// Opens the DM if there is none. Nothing is sent to the other person
async function dmWith(user) {
  if (dms.has(user)) return dms.get(user);
  let id = jisr.state.dms().find((c) => c.type === 1 && (c.recipient_ids ?? c.recipients?.map((r) => r.id) ?? []).includes(user))?.id;
  if (!id) {
    const res = await jisr.rest.post("/users/@me/channels", { recipients: [user] });
    if (res.status === 200) id = res.json()?.id;
    if (!id) throw new Error(`open DM: HTTP ${res.status}`);
  }
  dms.set(user, id);
  return id;
}

// Drawn in this Discord only, never sent. The button comes as an edit: should Discord refuse that, the
// message stays with its links
async function whisper(user, content, url) {
  try {
    const id = String((BigInt(Date.now()) - 1420070400000n) << 22n);
    const message = {
      id, nonce: id, channel_id: await dmWith(user), content, type: 0, flags: 64,
      author: { id: "0", username: "Voice Goblin", global_name: "Voice Goblin", discriminator: "0000", avatar: null, bot: true, public_flags: 0 },
      timestamp: new Date().toISOString(), edited_timestamp: null, tts: false, mention_everyone: false, pinned: false,
      mentions: [], mention_roles: [], attachments: [], embeds: [], components: [],
    };
    jisr.emit("MESSAGE_CREATE", message);
    // Style 5 is a link: it opens the channel and doesn't join it
    jisr.emit("MESSAGE_UPDATE", { ...message, components: [{ type: 1, components: [{ type: 2, style: 5, label: "Go to channel", url }] }] });
  } catch (err) {
    console.warn(err);
    if (warned.has(user)) return;
    warned.add(user);
    jisr.toast(`Couldn't open the DM with ${nameOf(user)}, you'll only get notifications`);
  }
}

// For leave, `place` is the channel they left
function tell(user, kind, place, before) {
  if (!(user in listed) || isMe(user)) return;
  const name = nameOf(user), room = (p) => `[${safe(roomName(p))}](${link(p)})`;
  if (jisr.settings.popup) jisr.toast(`${TITLE[kind](name)}\n${roomName(place)} · ${serverName(place)}`);
  if (!jisr.settings.whisper) return;
  const lines = [`**${TITLE[kind](safe(name))}**`];
  if (before) lines.push(`From: ${room(before)}`);
  lines.push(`Channel: ${room(place)}`, `Server: ${safe(serverName(place))}`, `Time: <t:${Math.floor(Date.now() / 1000)}:T>`);
  queue = queue.then(() => whisper(user, lines.join("\n"), link(place))); // one at a time, in the order things happened
}

function saw(state, guild) {
  const user = state?.user_id, own = state?.guild_id ?? guild, channel = state?.channel_id ?? null;
  if (!own || !(user in listed)) return; // a private call has no server
  const before = places.get(user) ?? null;
  if (!channel) {
    // Leaving the old server can be told after joining the new one
    if (before?.guild !== own) return;
    places.delete(user);
    if (jisr.settings.leaves) tell(user, "leave", before);
    return;
  }
  if (before?.channel === channel) return; // a mute or a camera
  const place = { guild: own, channel };
  places.set(user, place);
  if (!before) tell(user, "join", place);
  else if (jisr.settings.moves) tell(user, "move", place, before);
}
const forget = (guild) => { for (const [user, p] of places) if (p.guild === guild) places.delete(user); };
// Where people already are. It can be tens of thousands at once, so it only looks for those on the list
function fill(guild, states) {
  for (const s of states ?? []) if (s.user_id in listed && s.channel_id) places.set(s.user_id, { guild, channel: s.channel_id });
}
function find(user) {
  const s = jisr.state.voice(user);
  if (s?.channel_id && s.guild_id) places.set(user, { guild: s.guild_id, channel: s.channel_id });
  return places.get(user);
}
function snapshot(guild) {
  if (!guild?.id || !guild.voice_states) return;
  forget(guild.id);
  fill(guild.id, guild.voice_states);
}

function add(user) {
  if (user in listed) return;
  if (isMe(user)) return "The goblin already lives with you";
  if (Object.keys(listed).length >= MAX) return `The goblin only has ${MAX} eyes. Unwatch someone first`;
  listed[user] = nameOf(user);
  save();
  const p = find(user);
  return `👺 The goblin is watching ${nameOf(user)} (${Object.keys(listed).length}/${MAX})${p ? `\nIn voice now: ${roomName(p)} · ${serverName(p)}` : ""}`;
}
function remove(user) {
  if (!(user in listed)) return;
  const name = nameOf(user);
  delete listed[user];
  places.delete(user);
  warned.delete(user);
  save();
  return `The goblin stopped watching ${name}`;
}
function open() {
  const users = Object.keys(listed);
  jisr.page(`Voice Goblin (${users.length}/${MAX})`, users.length
    ? users.map((user) => {
      const p = places.get(user);
      return { title: nameOf(user), text: p ? `🟢 ${roomName(p)} · ${serverName(p)}` : "Not in voice, as far as you can see", buttons: [...(p ? [{ label: "Go to channel", onPress: () => jisr.open(`discord://-/channels/${p.guild}/${p.channel}`) }] : []), { label: "Unwatch", danger: true, onPress: () => (remove(user), open()) }] };
    })
    : "The goblin is watching nobody. Right-click someone and choose Watch in Voice.");
}

jisr.plugin({
  settings: {
    popup: { type: "switch", title: "Notification", description: "إشعار لما يتحرك أحد من قائمتك", default: true },
    whisper: { type: "switch", title: "Message in your DM with them", description: "رسالة ما يشوفها إلا أنت · Only you see it", default: true },
    moves: { type: "switch", title: "When they switch", description: "لما ينتقل لروم ثاني", default: true },
    leaves: { type: "switch", title: "When they leave", description: "لما يطلع من الصوت", default: true },
  },
  commands: [{ name: "goblin", description: "[@user] تراقبه أو توقف، وبدون اسم تطلع القائمة · Watch or unwatch someone, or show the list", run(text) {
    const user = text.match(/\d{15,20}/)?.[0];
    return user ? (user in listed ? remove(user) : add(user)) : void open();
  } }],
  buttons: [
    { id: "watch", place: "user-menu", label: "Watch in Voice", visible: ({ user }) => !isMe(user) && !(user in listed), onPress: ({ user }) => add(user) },
    { id: "unwatch", place: "user-menu", label: "Unwatch in Voice", danger: true, visible: ({ user }) => user in listed, onPress: ({ user }) => remove(user) },
    { id: "list", place: "titlebar", label: "Voice Goblin", icon: ICON, onPress: open },
  ],
  events: {
    READY_SUPPLEMENTAL: (d) => void (places.clear(), dms.clear(), d.guilds?.forEach((g) => fill(g.id, g.voice_states))),
    GUILD_CREATE: (d) => void snapshot(d),
    GUILD_DELETE: (d) => void (d.unavailable || forget(d.id)),
    VOICE_STATE_UPDATE: (s) => void saw(s),
    VOICE_STATE_UPDATE_BATCH: (d) => void d.voice_states?.forEach((s) => saw(s, d.guild_id)),
    // Quiet servers tell it this way
    PASSIVE_UPDATE_V2(d) {
      d.updated_voice_states?.forEach((s) => saw(s, d.guild_id));
      d.removed_voice_states?.forEach((user) => saw({ user_id: user }, d.guild_id));
    },
  },
  // Turned on while Discord is open: where people are already
  start: () => Object.keys(listed).forEach(find),
});
