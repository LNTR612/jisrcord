// @version 2.3.0
// @default on
// @permissions gateway
// Somebody really muted or deafened sends no sound at all. Phoenix counts the audio packets that
// arrive from each person, so sound from someone who looks silent is the proof.
const FLAG = "🚩 ";
const GRACE = 4000; // the last words before a mute still arrive for a moment
const ENOUGH = 50; // packets of 20 ms: one second of sound
let caught = {};
const quiet = new Map(); // user -> { since, channel, base, flagged, state }, for as long as they look silent
const silent = (s) => !!(s?.channel_id && (s.self_mute || s.self_deaf));

const track = (s) => {
  if (!s?.user_id) return s;
  const q = quiet.get(s.user_id);
  if (!silent(s)) quiet.delete(s.user_id);
  else if (q?.channel === s.channel_id) q.state = s;
  else quiet.set(s.user_id, { since: Date.now(), channel: s.channel_id, state: s });
  return mark(s);
};
// The flag is there only while they are caught in the act. When they unmute it goes away by itself
const mark = (s) => {
  const user = s.member?.user;
  if (!jisr.settings.badge || !quiet.get(s.user_id)?.flagged || !user) return s;
  const name = s.member.nick || user.global_name || user.username;
  return name.startsWith(FLAG) ? s : { ...s, member: { ...s.member, nick: (FLAG + name).slice(0, 32) } };
};

const heard = ({ channel: said, call, users }) => {
  const me = jisr.state.me()?.id, channel = jisr.state.voice(me)?.channel_id;
  // A stream's sound is not a voice. Phoenix mostly leaves out which channel it is, but says if it is a call
  if (!channel || (said ? said !== channel : !call)) return;
  for (const { user_id: id, packets } of users) {
    const state = jisr.state.voice(id), user = jisr.state.user(id);
    // Music bots are deafened and play all day
    if (id === me || !silent(state) || state.channel_id !== channel || !user || user.bot) continue;
    if (quiet.get(id)?.channel !== channel) quiet.set(id, { since: Date.now(), channel, state });
    const q = quiet.get(id);
    if (Date.now() - q.since < GRACE) continue;
    if (q.base === undefined || packets < q.base) q.base = packets;
    if (q.flagged || packets - q.base < ENOUGH) continue;
    q.flagged = true;
    const now = Date.now(), before = caught[id];
    caught[id] = { count: (before?.count ?? 0) + 1, first: before?.first ?? now, last: now, name: user.global_name || user.username };
    if (jisr.settings.remember) jisr.storage.set("proved", caught);
    if (jisr.settings.notify) jisr.toast(`🚩 ${caught[id].name} صوته يوصل وهو ${state.self_deaf ? "مدفّن" : "مكتوم"}`);
    if (jisr.settings.badge) jisr.emit("VOICE_STATE_UPDATE", mark(q.state.member ? q.state : { ...state, member: { user, roles: [], nick: null } }));
  }
};

function show() {
  const list = Object.values(caught).sort((a, b) => b.last - a.last).slice(0, 50).map((c) => ({ title: `🚩 ${c.name} ×${c.count}`, text: new Date(c.last).toString().slice(0, 21) }));
  const clear = { label: "Clear the List", danger: true, onPress: () => ((caught = {}), jisr.storage.set("proved", caught), show()) };
  jisr.page("Fake Deafen", list.length ? [...list, { buttons: [clear] }] : "Nobody was caught yet.");
}
jisr.plugin({
  settings: {
    notify: { type: "switch", title: "Notify", description: "إشعار أول ما ينمسك أحد", default: true },
    badge: { type: "switch", title: "🚩 next to the name", description: "علامة جنب الاسم وهو يتكلم مدفّن، وتروح إذا شال الدفن", default: true },
    remember: { type: "switch", title: "Remember across restarts", description: "يحفظ القائمة بعد التسكير", default: true },
  },
  buttons: [{ id: "caught", place: "user-menu", label: "Fake Deafen",
    rows: ({ user }) => (user === jisr.state.me()?.id ? { label: "Who Faked Deafen" } : caught[user] ? { label: `Faked deafen ×${caught[user].count}` } : null),
    onPress: () => show() }],
  events: {
    VOICE_AUDIO: heard,
    VOICE_STATE_UPDATE: track,
    VOICE_STATE_UPDATE_BATCH: (d) => ({ ...d, voice_states: (d.voice_states ?? []).map(track) }),
  },
  start() {
    // The list from before 2.0 was made from a signal that also came from people who were really deafened
    if (jisr.storage.get("caught")) jisr.storage.set("caught", null);
    if (jisr.settings.remember) caught = jisr.storage.get("proved") ?? {};
  },
});
