// @version 2.0.0
// @permissions gateway
// Discord shows somebody invisible as offline and tells nobody the difference. What they do still arrives, so writing,
// typing, reacting or using voice while they show as offline gives them away. Who does nothing looks just like offline.
// 9at00's own, from Sunbird. New here: it knows who is offline without a restart, voice in quiet servers, and who stays
// in voice while they show as offline.
const arabic = !!jisr.arabic?.(), say = (ar, en) => (arabic ? ar : en);
// Somebody coming online can act before their new status arrives, so they were offline this long before, and still are this long after
const BEFORE = 10000, AFTER = 5000, STAYS = 20000;
const FRESH = 5 * 60000; // Discord keeps sending a member's status only while their server is open
const COLOR = "#b39ddb";
const status = new Map(); // user -> { online, since, at, guild }
const names = new Map(), bots = new Set(), checking = new Set(), shown = new Set();
const voice = new Map(); // user -> how they were in voice
const caught = new Map(); // user -> { count, first, last, what, told }
let last = "", clock = null, runs = 0;

const isMe = (user) => user === jisr.state.me()?.id;
const isFriend = (user) => jisr.state.relationship(user) === 1;
const nameOf = (user) => { const u = jisr.state.user(user); return names.get(user) || u?.global_name || u?.username || user; };
const cut = (map, most) => { if (map.size > most) map.delete(map.keys().next().value); };
function meet(user, nick) {
  if (!user?.id) return;
  if (user.bot) bots.add(user.id);
  if (user.username) (names.delete(user.id), names.set(user.id, nick || user.global_name || user.username), cut(names, 3000));
}

function learn(user, online, guild = null) {
  if (!user || isMe(user)) return;
  const now = Date.now(), before = status.get(user);
  status.delete(user);
  status.set(user, { online, since: before?.online === online ? before.since : now, at: now, guild });
  cut(status, 5000);
  if (online && caught.delete(user)) expire(); // nothing left to reveal
  // Closing Discord ends the call with it, so who stays in it is still there
  if (!online && before?.online && jisr.state.voice(user)?.channel_id) setTimeout(() => { if (jisr.state.voice(user)?.channel_id) active(user, say("باقي في الصوت", "Stayed in voice")); }, STAYS);
}
const presence = (p, guild) => { if (p?.status) learn(p.user?.id ?? p.user_id, p.status !== "offline" && p.status !== "invisible", guild ?? p.guild_id ?? null); };
/** Discord lists only the friends who are online, so all others are offline. */
function settle() {
  if (!jisr.state.me()) return;
  for (const [user, kind] of Object.entries(jisr.state.relationships() ?? {})) if (kind === 1) { const p = jisr.state.presence(user); learn(user, !!p?.status && p.status !== "offline" && p.status !== "invisible"); }
}

/** Why somebody can't be caught now, or null. */
function unfit(user) {
  const known = status.get(user);
  if (!known) return say("حالته مو معروفة للحين", "their status is not known yet");
  if (known.online) return say("مبيّن متصل", "they show as online");
  const open = jisr.state.channel(jisr.state.active() ?? "")?.guild_id;
  if (!isFriend(user) && !(jisr.settings.members && known.guild && known.guild === open && Date.now() - known.at < FRESH)) return say("مو مراقب", "not watched");
  return Date.now() - known.since < BEFORE ? say("توه صار أوفلاين", "they only just went offline") : null;
}
function active(user, what) {
  if (!user || isMe(user) || bots.has(user) || jisr.state.user(user)?.bot || checking.has(user)) return;
  const note = (result) => { if (isFriend(user)) last = `${nameOf(user)}, ${what}: ${result}`; };
  const why = unfit(user), run = runs;
  if (why) return note(why);
  const { since } = status.get(user);
  checking.add(user);
  setTimeout(() => {
    checking.delete(user);
    if (run !== runs) return;
    const after = status.get(user);
    if (!after || after.online || after.since !== since) return note(say("دخل متصل", "they came online"));
    const now = Date.now(), known = caught.get(user), told = !!known?.told && now - known.last < keep();
    caught.set(user, { count: (known?.count ?? 0) + 1, first: known?.first ?? now, last: now, what, told });
    note(say("انمسك", "caught"));
    expire();
  }, AFTER);
}

const FLAGS = ["self_mute", "self_deaf", "self_video", "self_stream"];
function heard(s, guild) {
  const user = s?.user_id;
  if (!user) return;
  meet(s.member?.user, s.member?.nick);
  const before = voice.get(user), looks = FLAGS.map((f) => !!s[f]).join();
  if (!s.channel_id) return void voice.delete(user);
  voice.set(user, looks);
  // Moderators can move and mute people, so only what they do themselves counts
  if (before === undefined) active(user, say("دخل روم", "Joined voice"));
  else if (before !== looks) active(user, say("غيّر المايك أو الكام", "Changed their mic, camera or stream"));
}
const there = (states) => states?.forEach((s) => s.user_id && s.channel_id && voice.set(s.user_id, FLAGS.map((f) => !!s[f]).join()));

const keep = () => (Number(jisr.settings.minutes) || 10) * 60000;
/** Puts up the marks that came and takes down those that ran out. */
function expire() {
  for (const user of new Set([...shown, ...caught.keys()])) {
    const c = caught.get(user), on = !!c && Date.now() - c.last < keep();
    if (on === shown.has(user)) continue;
    if (on) {
      shown.add(user);
      if (!c.told && jisr.settings.notify) jisr.toast(say(`${nameOf(user)} مو أوفلاين: ${c.what}`, `${nameOf(user)} is not really offline: ${c.what}`));
      c.told = true;
    } else shown.delete(user);
    if (jisr.settings.memberList) jisr.refresh("member", user);
    if (jisr.settings.messages) jisr.refresh("name");
  }
}
const mark = (user) => (shown.has(user) ? [{ icon: "EyeSlash", color: COLOR }] : []);
const redraw = () => { jisr.refresh("member"); jisr.refresh("name"); };
const ago = (at) => { const m = Math.floor((Date.now() - at) / 60000); return m < 1 ? say("الحين", "just now") : m < 60 ? say(`قبل ${m} د`, `${m} min ago`) : say(`قبل ${Math.floor(m / 60)} س`, `${Math.floor(m / 60)} h ago`); };

function open() {
  const friends = Object.entries(jisr.state.relationships() ?? {}).filter(([, kind]) => kind === 1).map(([id]) => id), off = friends.filter((id) => status.get(id)?.online === false).length;
  const rows = [...caught].sort((a, b) => b[1].last - a[1].last).slice(0, 50).map(([user, c]) => ({ title: nameOf(user), text: `${c.what} · ${ago(c.last)} · ×${c.count}`, buttons: [{ label: say("احذف", "Clear"), danger: true, onPress: () => (caught.delete(user), expire(), open()) }] }));
  jisr.page(say("كاشف الأوفلاين الوهمي", "Fake Offline"), [
    { title: say(`يراقب ${off} أوفلاين من ${friends.length} صديق`, `Watching ${off} offline friends of ${friends.length}`), text: last || say("ما صار شي للحين", "Nothing happened yet") },
    ...rows,
    { text: say("العلامة مؤشر قوي مو دليل قاطع: الرد من إشعار الجوال يبان نفس الشي.", "They were probably invisible. Replying from a phone's notification can look the same.") },
  ]);
}

jisr.plugin({
  history: true,
  settings: {
    members: { type: "switch", title: "Server members too", description: say("مو الأصدقاء بس. دقته أقل، وللسيرفر المفتوح بس", "Not only friends. Less certain, and only in the server you have open"), default: false },
    minutes: { type: "slider", title: "Keep the mark for", description: say("كم دقيقة من آخر نشاط", "Minutes since they were last active"), min: 1, max: 60, step: 1, default: 10, onChange: expire },
    notify: { type: "switch", title: "Notify me", description: say("تنبيه لما ينمسك أحد", "When someone gets the mark"), default: true },
    memberList: { type: "switch", title: "Mark in the member and DM lists", description: say("العلامة في قائمة الأعضاء والخاص", "Beside names there"), default: true, onChange: redraw },
    messages: { type: "switch", title: "Mark beside names in chat", description: say("العلامة جنب الاسم في الشات", "Beside who wrote"), default: true, onChange: redraw },
    list: { type: "open", title: "Who was caught", description: say("مين انمسك، ومتى، وكم مرة", "Who, when and how often"), onChange: () => open() },
  },
  buttons: [{ id: "seen", place: "user-menu", label: "Seen while offline", rows: ({ user }) => (caught.has(user) ? { label: say(`نشط وهو أوفلاين ×${caught.get(user).count}`, `Seen while offline ×${caught.get(user).count}`) } : null), onPress: open }],
  events: {
    // `state` has it a moment later
    READY_SUPPLEMENTAL(d) {
      voice.clear();
      d.guilds?.forEach((g) => there(g.voice_states));
      setTimeout(settle, 100);
    },
    GUILD_CREATE: (d) => { d.presences?.forEach((p) => presence(p, d.id)); there(d.voice_states); },
    PRESENCE_UPDATE: (d) => { meet(d.user); presence(d); },
    GUILD_MEMBER_LIST_UPDATE(d) {
      if (!jisr.settings.members) return;
      for (const op of d.ops ?? []) for (const { member: m } of op.items ?? [op.item ?? {}]) if (m) { meet(m.user, m.nick); if (!isFriend(m.user?.id)) presence({ user_id: m.user?.id, status: m.presence?.status }, d.guild_id); }
    },
    RELATIONSHIP_ADD: (d) => { meet(d.user); },
    // Webhooks, joins and the like are not somebody writing
    MESSAGE_CREATE(d) { if (!d.webhook_id && (d.type === 0 || d.type === 19 || d.type === undefined)) { meet(d.author, d.member?.nick); active(d.author?.id, say("أرسل رسالة", "Sent a message")); } },
    // Discord also sends this when it adds a link's preview, long after any edit
    MESSAGE_UPDATE(d) { if (!d.webhook_id && Math.abs(Date.now() - Date.parse(d.edited_timestamp ?? "")) < 15000) { meet(d.author); active(d.author?.id, say("عدّل رسالة", "Edited a message")); } },
    TYPING_START: (d) => { meet(d.member?.user, d.member?.nick); active(d.user_id, say("يكتب", "Typing")); },
    MESSAGE_REACTION_ADD: (d) => { meet(d.member?.user, d.member?.nick); active(d.user_id, say("حط رياكشن", "Added a reaction")); },
    MESSAGE_POLL_VOTE_ADD: (d) => { active(d.user_id, say("صوّت", "Voted in a poll")); },
    VOICE_CHANNEL_EFFECT_SEND: (d) => { active(d.user_id, say("شغّل صوت", "Played a sound")); },
    VOICE_STATE_UPDATE: (s) => { heard(s); },
    VOICE_STATE_UPDATE_BATCH: (d) => { d.voice_states?.forEach((s) => heard(s, d.guild_id)); },
    PASSIVE_UPDATE_V2(d) { d.updated_voice_states?.forEach((s) => heard(s, d.guild_id)); d.removed_voice_states?.forEach((user) => voice.delete(user)); },
  },
  start() {
    settle(); // turned on while Discord is open
    for (const user of status.keys()) { const s = jisr.state.voice(user); if (s?.channel_id) there([s]); }
    clock = setInterval(expire, 15000);
    jisr.draw("member", (id) => (jisr.settings.memberList ? mark(id) : []));
    jisr.draw("name", (id) => (jisr.settings.messages ? mark(jisr.state.message(id)?.author?.id) : []));
  },
  stop() {
    runs++;
    clearInterval(clock);
  },
});
