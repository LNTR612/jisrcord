// @version 3.1.0
// @default off
// @permissions gateway
// Equicord's UserVoiceShow: a mark at everyone who is in voice, in lists, messages and profiles.
// Written for Jisr: the original missed who came or went in quiet servers, and its Join did nothing from outside voice
const arabic = !!jisr.arabic?.(), say = (ar, en) => (arabic ? ar : en);
const DIRECT = [1, 3]; // a call in a direct message or a group
const me = () => jisr.state.me()?.id;
/** Where somebody is in voice, if you can see that room: { v, room }. */
function at(user) {
  const v = user && jisr.state.voice(user), room = v?.channel_id && jisr.state.channel(v.channel_id);
  return room && (DIRECT.includes(room.type) || jisr.state.sees(room.id)) ? { v, room } : null;
}
const named = (id) => { const u = jisr.state.user(id); return u?.global_name || u?.username || id; };
const title = (room) => room.name || say("مكالمة", "a call");
const section = (room) => (room.parent_id && jisr.state.channel(room.parent_id)?.name) || "";
const mark = (user) => {
  const here = at(user);
  if (!here) return [];
  const { v } = here;
  return [{ icon: v.deaf || v.self_deaf ? "HeadphonesSlash" : v.mute || v.self_mute ? "MicrophoneSlash" : "VoiceNormal", color: "muted" }];
};
/** In lists, with a button that takes you to where they are while the pointer is on them. */
const inList = (user) => mark(user).map((m) => ({ ...m, button: "ArrowLargeRight", tip: `${say("روح لـ", "Go to ")}${title(at(user).room)}`, onPress: () => show(user) }));

/** Shows the server the room is in. A link to the room itself would join it, so it goes to a text channel near it. */
function show(user) {
  const here = at(user);
  if (!here) return jisr.toast(say(`${named(user)} مو في روم الحين`, `${named(user)} is not in voice now`));
  const { room } = here;
  if (!room.guild_id) return jisr.open(`discord://-/channels/@me/${room.id}`);
  const where = section(room);
  jisr.toast(where ? `${title(room)} · ${where}` : title(room));
  if (jisr.state.channel(jisr.state.active() ?? "")?.guild_id === room.guild_id) return; // already there
  const texts = jisr.state.channels(room.guild_id).filter((c) => (c.type === 0 || c.type === 5) && jisr.state.sees(c.id)).sort((a, b) => (b.parent_id === room.parent_id) - (a.parent_id === room.parent_id) || (a.position ?? 0) - (b.position ?? 0));
  if (texts.length) jisr.open(`discord://-/channels/${room.guild_id}/${texts[0].id}`);
}
function join(user) {
  const here = at(user), mine = jisr.state.voice(me());
  if (!here) return show(user);
  const { room } = here;
  if (mine?.channel_id === room.id) return jisr.toast(say("أنت معه في نفس الروم", "You are in that room already"));
  // From outside voice Discord connects by itself only when the room is opened in it
  if (!mine?.channel_id) return jisr.open(`discord://-/channels/${room.guild_id ?? "@me"}/${room.id}`);
  jisr.send(4, { guild_id: room.guild_id ?? null, channel_id: room.id, self_mute: !!mine.self_mute, self_deaf: !!mine.self_deaf, self_video: false });
}
function who(user) {
  const here = at(user);
  if (!here) return show(user);
  const { room } = here, all = jisr.state.voiceIn(room.id), server = room.guild_id && jisr.state.guild(room.guild_id)?.name;
  const face = (id) => { const u = jisr.state.user(id); return u?.avatar ? `https://cdn.discordapp.com/avatars/${id}/${u.avatar}.webp?size=64` : `https://cdn.discordapp.com/embed/avatars/${Number((BigInt(id) >> 22n) % 6n)}.png`; };
  const doing = (v) => [(v.mute || v.self_mute) && say("ميوت", "Muted"), (v.deaf || v.self_deaf) && say("دفن", "Deafened"), v.self_stream && say("يبث", "Streaming"), v.self_video && say("كاميرا", "Camera")].filter(Boolean).join(" · ");
  const w = jisr.window({
    title: title(room), size: "sm",
    body: { type: "stack", gap: 12, children: [
      { type: "text", text: [server, section(room), `${all.length}`].filter(Boolean).join(" · "), color: "muted" },
      { type: "scroll", maxHeight: 320, children: all.slice(0, 50).map((v) => ({ type: "row", gap: 10, children: [{ type: "avatar", src: face(v.user_id), size: 28 }, { type: "text", text: named(v.user_id) }, { type: "text", text: doing(v), color: "muted" }] })) },
    ] },
    footer: [{ label: say("مكان الروم", "Go to server"), variant: "secondary", action: "go" }, { label: say("ادخل الروم", "Join"), variant: "primary", action: "join" }],
    onAction(action) { w.close(); if (action === "go") show(user); else if (action === "join") join(user); },
  });
}

// Everyone is asked about again, once for all that came together and after jisr.state has it
let due = false;
function refresh() {
  if (due) return;
  due = true;
  setTimeout(() => {
    due = false;
    if (jisr.settings.showInMemberList) jisr.refresh("member");
    if (jisr.settings.showInMessages) jisr.refresh("name");
  }, 150);
}
/** One person, without asking about all the others. */
const one = (user) => setTimeout(() => { if (jisr.settings.showInMemberList) jisr.refresh("member", user); }, 0);
// Quiet servers tell of voice in lists
const listed = (d) => { if (d.updated_voice_states?.length || d.removed_voice_states?.length) refresh(); };
const last = new Map(); // user -> how their mark looked, as most updates change nothing of it
const toggle = (title, description, ar) => ({ type: "switch", title, description: say(ar, description), default: true, onChange: refresh });
jisr.plugin({
  settings: {
    showInMemberList: toggle("Member List", "Show a user's Voice Channel indicator in the member and DMs list", "العلامة في قائمة الأعضاء والخاص"),
    showInMessages: toggle("Messages", "Show a user's Voice Channel indicator in messages", "العلامة جنب الاسم في الشات"),
    showInUserProfileModal: toggle("Profiles", "Show a user's Voice Channel indicator in their profile", "الروم في بروفايل الشخص"),
  },
  buttons: [
    { id: "profile", place: "profile", label: "Voice", show: ({ user }) => { const here = jisr.settings.showInUserProfileModal && at(user); return here ? { label: `${say("في", "In Voice:")} ${title(here.room)}` } : null; }, onPress: ({ user }) => who(user) },
  ],
  events: {
    VOICE_STATE_UPDATE(d) {
      const now = JSON.stringify([d.channel_id, d.mute || d.self_mute, d.deaf || d.self_deaf]);
      if (last.get(d.user_id) === now) return;
      if (last.size > 5000) last.clear();
      last.set(d.user_id, now);
      one(d.user_id);
      if (jisr.settings.showInMessages) refresh();
    },
    VOICE_STATE_UPDATE_BATCH: refresh, PASSIVE_UPDATE_V1: listed, PASSIVE_UPDATE_V2: listed,
    READY_SUPPLEMENTAL: refresh, GUILD_CREATE: refresh, GUILD_DELETE: refresh,
  },
  start() {
    jisr.draw("member", (id) => (jisr.settings.showInMemberList ? inList(id) : []));
    jisr.draw("name", (id) => (jisr.settings.showInMessages ? mark(jisr.state.message(id)?.author?.id) : []));
  },
});
