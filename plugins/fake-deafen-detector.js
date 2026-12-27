// @version 1.0.0
// @default on
// @permissions gateway
const FLAG = "🚩 ";
const GRACE = 1500; // a mute reaches others a moment before the last words do
let caught = {};
const mutedAt = new Map(); // user -> when they started to look silent
const silent = (s) => !!(s?.channel_id && (s.self_mute || s.self_deaf));

const track = (s) => {
  if (!s?.user_id) return s;
  if (!silent(s)) mutedAt.delete(s.user_id);
  else if (!mutedAt.has(s.user_id)) mutedAt.set(s.user_id, Date.now());
  return mark(s);
};
const nameOf = (member, user) => member?.nick || user?.global_name || user?.username;
const mark = (s) => {
  const user = s.member?.user;
  if (!jisr.settings.badge || !caught[s.user_id] || !user) return s;
  const name = nameOf(s.member, user);
  return name.startsWith(FLAG) ? s : { ...s, member: { ...s.member, nick: (FLAG + name).slice(0, 32) } };
};
const save = () => jisr.settings.remember && jisr.storage.set("caught", caught);

const heard = ({ user_id: id, speaking }) => {
  if (!id || !(speaking & 1) || id === jisr.state.me()?.id) return;
  const state = jisr.state.voice(id);
  if (!silent(state)) return;
  const since = mutedAt.get(id) ?? (mutedAt.set(id, Date.now()), Date.now());
  if (Date.now() - since < GRACE) return;
  const now = Date.now();
  const first = !caught[id];
  const user = jisr.state.user(id);
  caught[id] = { count: (caught[id]?.count ?? 0) + 1, first: caught[id]?.first ?? now, last: now, name: user?.global_name || user?.username || caught[id]?.name || id };
  save();
  if (!first) return;
  if (jisr.settings.notify) jisr.toast(`🚩 ${caught[id].name} يتكلم وهو ${state.self_deaf ? "مدفّن" : "مكتوم"}`);
  // Seen again right away with the flag, instead of at their next change
  if (jisr.settings.badge && user) jisr.emit("VOICE_STATE_UPDATE", mark({ ...state, member: { user, roles: [], nick: null } }));
};

jisr.plugin({
  settings: {
    notify: { type: "switch", title: "Notify", description: "إشعار أول ما ينمسك أحد", default: true },
    badge: { type: "switch", title: "🚩 next to the name", description: "علامة جنب الاسم في الروم الصوتي", default: true },
    remember: { type: "switch", title: "Remember across restarts", description: "يحفظ القائمة بعد التسكير", default: true },
  },
  commands: [
    {
      name: "fakers",
      description: "Who was caught · `clear` empties the list",
      run(args) {
        if (args === "clear") {
          caught = {};
          jisr.storage.set("caught", caught);
          return "🚩 List cleared.";
        }
        const list = Object.entries(caught).sort((a, b) => b[1].last - a[1].last).slice(0, 30);
        if (!list.length) return "🚩 Nobody was caught yet.";
        return list.map(([id, c]) => `🚩 <@${id}> ×${c.count}, last <t:${Math.floor(c.last / 1000)}:R>`).join("\n") + "\n-# A hint, not proof.";
      },
    },
  ],
  events: {
    VOICE_SPEAKING: heard,
    VOICE_STATE_UPDATE: track,
    VOICE_STATE_UPDATE_BATCH: (d) => ({ ...d, voice_states: (d.voice_states ?? []).map(track) }),
  },
  start() {
    if (jisr.settings.remember) caught = jisr.storage.get("caught") ?? {};
  },
});
