// @version 1.3.0
// @permissions gateway rest
const ids = () => jisr.storage.get("with") ?? [];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || "?";
const mine = () => jisr.state.voice(jisr.state.me()?.id);
const refused = new Set(); // servers that said no, told about once
let pulling = false, again = false;

/** Brings everybody on the list to the channel I am in. */
async function pull() {
  if (pulling) return void (again = true);
  pulling = true;
  try {
    do {
      again = false;
      for (const id of ids()) {
        const me = mine(), them = jisr.state.voice(id);
        // Discord only moves people who are in voice, and only inside one server
        if (!me?.guild_id || them?.guild_id !== me.guild_id || them.channel_id === me.channel_id) continue;
        const res = await jisr.rest.patch(`/guilds/${me.guild_id}/members/${id}`, { channel_id: me.channel_id });
        if (res.ok) refused.delete(me.guild_id);
        else if (!refused.has(me.guild_id)) {
          refused.add(me.guild_id);
          jisr.toast(res.status === 403 ? "ما عندك صلاحية نقل الأعضاء هنا" : `Discord: HTTP ${res.status}`);
        }
      }
    } while (again);
  } finally {
    pulling = false;
  }
}
const add = (id) => ((leader === id && (leader = null)), jisr.storage.set("with", [...new Set([...ids(), id])]), refused.clear(), jisr.toast(`🧲 ${named(id)} بيجي معك`), pull());
const drop = (id) => (jisr.storage.set("with", ids().filter((x) => x !== id)), jisr.toast(`🧲 ${named(id)} ما عاد يجي معك`));

let at = null; // the channel I was in
let leader = null, going = null; // who I follow, and where to right now
let flags = { self_mute: false, self_deaf: false, self_video: false };
function chase() {
  const them = leader && jisr.state.voice(leader), me = mine();
  // Discord tells only of voice in servers I am in too, so wherever they show up I can try to go
  if (!them?.channel_id || them.channel_id === me?.channel_id) return;
  going = them.channel_id;
  jisr.send(4, { ...flags, guild_id: them.guild_id ?? null, channel_id: them.channel_id });
}
const unfollow = (why) => { if (leader) (jisr.toast(why), (leader = null)); };
const moved = () => {
  const now = mine()?.channel_id ?? null;
  if (now === at) return;
  at = now;
  // Leaving, or going somewhere on your own, ends it
  if (!now) unfollow("وقفت اللحاق لأنك طلعت من الصوت");
  else if (leader && now !== going && now !== jisr.state.voice(leader)?.channel_id) unfollow("وقفت اللحاق لأنك اخترت روم بنفسك");
  if (now) pull().catch((err) => console.error(err));
};
const look = () => void setTimeout(moved, 0); // after `state` has taken it in
jisr.plugin({
  buttons: [
    { id: "list", place: "user-menu", label: "Comes With Me", rows: ({ user }) => (user === jisr.state.me()?.id && ids().length ? { label: `Comes with me (${ids().length})`, items: [...ids().map((id) => ({ id, label: `Stop ${named(id)}` })), { id: "all", label: "Stop everyone", danger: true }] } : null), onPress: (_, item) => void (item === "all" ? jisr.storage.set("with", []) : item && drop(item)) },
    { id: "come", place: "user-menu", icon: "UserPlus", label: "Come with me", visible: ({ user }) => user !== jisr.state.me()?.id && !ids().includes(user), onPress: ({ user }) => add(user) },
    { id: "follow", place: "user-menu", label: "Follow in voice", visible: ({ user }) => user !== jisr.state.me()?.id && leader !== user, onPress({ user }) {
      if (ids().includes(user)) jisr.storage.set("with", ids().filter((x) => x !== user));
      leader = user;
      jisr.toast(`👣 تلحق ${named(user)} وين ما راح`);
      chase();
    } },
    { id: "unfollow", place: "user-menu", label: "Unfollow in voice", visible: ({ user }) => leader === user, onPress: ({ user }) => unfollow(`وقفت اللحاق بـ${named(user)}`) },
    { id: "stay", place: "user-menu", icon: "UserMinus", label: "Stop coming with me", danger: true, visible: ({ user }) => ids().includes(user), onPress: ({ user }) => drop(user) },
  ],
  send: { 4: (s) => void (flags = { self_mute: !!s.self_mute, self_deaf: !!s.self_deaf, self_video: !!s.self_video }) },
  events: {
    VOICE_STATE_UPDATE: (s) => void (s.user_id === jisr.state.me()?.id ? look() : s.user_id === leader && setTimeout(chase, 0)),
    VOICE_STATE_UPDATE_BATCH: () => (look(), void setTimeout(chase, 0)),
  },
  start: () => void (at = mine()?.channel_id ?? null),
});
