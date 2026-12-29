// @version 1.5.0
// @permissions gateway rest
// { guild, channel, user, name, did }. `did` is what this plugin put on them, to take off again. Ones from before 1.1.0 don't say
const load = () => (jisr.storage.get("entries") ?? []).map((e) => ({ ...e, did: e.did ?? { mute: !!jisr.settings.serverMute, deaf: !!jisr.settings.serverDeafen } }));
const save = (list) => (jisr.storage.set("entries", list), jisr.redraw());
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const listed = (channel, user) => load().find((e) => e.channel === channel && e.user === user);
// What it does, for the log in Debug Dev
const times = new Map(); // "channel:user" -> how often since Discord started
const place = (e) => `${jisr.state.channel(e.channel)?.name ?? e.channel} (${jisr.state.guild(e.guild)?.name ?? e.guild})`;
const note = (what, e, more = "") => console.info(`${what} ${e.name} · ${place(e)}${more && ` · ${more}`}`);
const busy = new Set(), refused = new Set();
// Discord unmutes nobody who is not in a voice channel, so theirs waits here until they join one: "guild:user" -> { mute, deaf }
const owed = () => jisr.storage.get("owed") ?? {};
async function undo(user) {
  const v = jisr.state.voice(user), key = `${v?.guild_id}:${user}`, what = v?.channel_id && owed()[key];
  if (!what || busy.has(user)) return;
  const body = { ...(what.mute && v.mute && { mute: false }), ...(what.deaf && v.deaf && { deaf: false }) };
  busy.add(user);
  try {
    const res = Object.keys(body).length ? await jisr.rest.patch(`/guilds/${v.guild_id}/members/${user}`, body) : { ok: true };
    if (res.ok) { const { [key]: _, ...rest } = owed(); jisr.storage.set("owed", rest); }
    else jisr.toast(res.status === 403 ? `تحتاج صلاحية Mute وDeafen Members عشان تفك ${named(user)}` : `ما انفك الميوت عن ${named(user)} (${res.status})`);
  } finally { busy.delete(user); }
}
/** Lets `user` in again, into `channel` alone or everywhere, and takes the mute and the deafen off that came with it. */
async function forgive(user, channel) {
  const all = load(), gone = all.filter((e) => e.user === user && (!channel || e.channel === channel)), left = all.filter((e) => !gone.includes(e));
  if (!gone.length) return;
  save(left);
  for (const e of gone) note("Let in again", e);
  const wait = owed();
  for (const e of gone) {
    const still = left.find((x) => x.user === user && x.guild === e.guild);
    if (still) { still.did = { mute: still.did.mute || e.did.mute, deaf: still.did.deaf || e.did.deaf }; continue; }
    const key = `${e.guild}:${user}`, before = wait[key] ?? {};
    if (e.did.mute || e.did.deaf) wait[key] = { mute: !!(before.mute || e.did.mute), deaf: !!(before.deaf || e.did.deaf) };
  }
  save(left);
  jisr.storage.set("owed", wait);
  await undo(user);
  const waits = Object.keys(owed()).some((key) => key.endsWith(`:${user}`)) && !jisr.state.voice(user)?.channel_id;
  jisr.toast(`${gone[0].name} يقدر يدخل الحين${waits ? "، وينفك عنه الميوت أول ما يدخل أي روم" : ""}`);
}
const people = () => {
  const all = load();
  return { type: "stack", gap: 8, children: all.length ? all.map((e) => ({ type: "card", children: [{ type: "row", justify: "between", children: [
    { type: "text", text: `${named(e.user) === e.user ? e.name : named(e.user)} · ${jisr.state.channel(e.channel)?.name ?? "?"} · ${jisr.state.guild(e.guild)?.name ?? "?"}` },
    { type: "button", id: `${e.channel}:${e.user}`, label: "Remove", variant: "danger", action: `${e.channel}:${e.user}` },
  ] }] })) : [{ type: "text", text: "Nobody is blacklisted.", color: "muted" }] };
};
const show = () => {
  const w = jisr.window({ title: "Voice blacklist", body: people(), onAction(action) { const [channel, user] = action.split(":"); forgive(user, channel).catch((err) => console.error(err)).then(() => w.update({ body: people() })); } });
};
async function enforce(user) {
  const v = jisr.state.voice(user), e = v && listed(v.channel_id, user);
  if (!e || busy.has(user)) return;
  busy.add(user);
  try {
    const res = await jisr.rest.patch(`/guilds/${e.guild}/members/${user}`, { channel_id: null, ...(jisr.settings.serverMute && { mute: true }), ...(jisr.settings.serverDeafen && { deaf: true }) });
    if (res.ok) {
      refused.delete(e.guild);
      const key = `${e.channel}:${user}`, extra = [jisr.settings.serverMute && "muted", jisr.settings.serverDeafen && "deafened"].filter(Boolean).join(" and ");
      times.set(key, (times.get(key) ?? 0) + 1);
      note("Kicked", e, [extra, `time ${times.get(key)}`].filter(Boolean).join(" · "));
      // Who was muted by somebody else stays so when they are let in
      const did = { mute: e.did.mute || !!(jisr.settings.serverMute && !v.mute), deaf: e.did.deaf || !!(jisr.settings.serverDeafen && !v.deaf) }, now = load(), entry = now.find((x) => x.channel === e.channel && x.user === user);
      if (entry) (entry.did = did), save(now);
      // Let in while Discord was still answering
      else if (did.mute || did.deaf) (jisr.storage.set("owed", { ...owed(), [`${e.guild}:${user}`]: did }));
    }
    else {
      console.warn(`Could not kick ${e.name} · ${place(e)} · ${res.status === 403 ? "you lack the Move Members permission" : `Discord answered ${res.status}`}`);
      if (!refused.has(e.guild)) {
        refused.add(e.guild);
        jisr.toast(res.status === 403 ? `تحتاج صلاحية Move Members عشان تمنع ${e.name}` : `ما انطرد ${e.name} (${res.status})`);
      }
    }
  } finally { busy.delete(user); }
}
const look = (user) => void setTimeout(() => enforce(user).then(() => undo(user)).catch((err) => console.error(err)), 0); // after `state` has taken it in
// Everybody is let in again whenever Discord starts. What was put on them comes off once they are seen in a voice channel
function empty() {
  const all = load();
  if (!all.length) return;
  const wait = owed();
  for (const e of all) {
    if (!e.did.mute && !e.did.deaf) continue;
    const key = `${e.guild}:${e.user}`, before = wait[key] ?? {};
    wait[key] = { mute: !!(before.mute || e.did.mute), deaf: !!(before.deaf || e.did.deaf) };
  }
  jisr.storage.set("owed", wait);
  save([]);
  console.info(`Emptied at start: ${all.map((e) => e.name).join(", ")}`);
}
jisr.plugin({
  start: empty,
  settings: {
    people: { type: "open", title: "Blacklisted people", description: "كل الممنوعين، وتشيل أي واحد منهم", onChange: show },
    serverMute: { type: "switch", title: "Server mute them too", description: "ينفك عنه لما تشيله من القائمة", default: false },
    serverDeafen: { type: "switch", title: "Server deafen them too", description: "ينفك عنه لما تشيله من القائمة", default: false },
  },
  buttons: [
    { id: "add", place: "user-menu", label: "Blacklist from voice channel", danger: true, beside: "voice",
      visible: ({ user }) => { const v = jisr.state.voice(user); return user !== jisr.state.me()?.id && !!v?.guild_id && !listed(v.channel_id, user); },
      onPress({ user }) {
        const v = jisr.state.voice(user);
        if (!v?.guild_id) return;
        save([...load(), { guild: v.guild_id, channel: v.channel_id, user, name: named(user), did: {} }]);
        refused.delete(v.guild_id);
        note("Blacklisted", listed(v.channel_id, user));
        jisr.toast(`🚫 ${named(user)} ممنوع من ${jisr.state.channel(v.channel_id)?.name ?? "الروم"}`);
        return enforce(user);
      } },
    { id: "forgive", place: "user-menu", label: "Unblacklist from voice channel", danger: true, beside: "voice", visible: ({ user }) => load().some((e) => e.user === user), onPress: ({ user }) => forgive(user) },
    { id: "list", place: "channel-menu", label: "Blacklist", danger: false, // who is kept out of this channel. A press lets them in again
      rows({ channel }) {
        if (![2, 13].includes(jisr.state.channel(channel)?.type)) return null;
        const all = load().filter((e) => e.channel === channel);
        if (!all.length) return { label: "Blacklist", danger: false, items: [{ id: "none", label: "Nobody here" }] };
        const items = all.map((e) => ({ id: e.user, label: `Remove ${named(e.user) === e.user ? e.name : named(e.user)}` }));
        return { label: "Blacklist", danger: false, items: all.length > 1 ? [...items, { id: "all", label: "Remove everyone", danger: true }] : items };
      },
      async onPress({ channel }, who) {
        if (who === "none") return;
        for (const e of who === "all" ? load().filter((e) => e.channel === channel) : [{ user: who }]) await forgive(e.user, channel);
      } },
  ],
  events: {
    READY_SUPPLEMENTAL: () => void setTimeout(() => { for (const key of Object.keys(owed())) undo(key.split(":")[1]).catch((err) => console.error(err)); }, 0),
    VOICE_STATE_UPDATE: (s) => void (s.channel_id && look(s.user_id)),
    VOICE_STATE_UPDATE_BATCH: (d) => void (d.voice_states ?? []).forEach((s) => look(s.user_id)),
    CHANNEL_DELETE: (c) => void (load().some((e) => e.channel === c.id) && save(load().filter((e) => e.channel !== c.id))),
  },
});
