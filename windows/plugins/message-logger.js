// @version 2.2.1
// @default on
// @permissions gateway
const KEEP = 1500; // messages remembered, newest last
const plain = jisr.plain ?? String; // An update brings the plugins first, and Jisr itself at the next start
const seen = new Map();
const log = [];
const EDIT = "\n-# ✏️ was: ";
const own = (m) => m.author?.id === jisr.state.me()?.id;
// Under the names the original has since 2.0.0
for (const [old, now] of [["deletes", "logDeletes"], ["edits", "logEdits"], ["ignoredUsers", "ignoreUsers"], ["ignoredChannels", "ignoreChannels"]]) if (jisr.settings[old] !== undefined && jisr.settings[now] === undefined) jisr.settings[now] = jisr.settings[old];
const listed = (key, id) => String(jisr.settings[key] ?? "").includes(id);
const flip = (key, id) => { const all = String(jisr.settings[key] ?? "").match(/\d{15,20}/g) ?? []; jisr.settings[key] = (all.includes(id) ? all.filter((x) => x !== id) : [...all, id]).join(", "); };
const toggle = (key, kind) => [["ignore", "Stop Logging", false], ["log", "Log Again", true]].map(([id, label, on]) => ({ id: `${id}-${kind}`, place: `${kind}-menu`, label: `${label} ${kind === "user" ? "Their Messages" : "This Channel"}`, visible: (t) => listed(key, t[kind]) === on && (kind === "user" ? t.user !== jisr.state.me()?.id : ![2, 4, 13].includes(jisr.state.channel(t.channel)?.type)), onPress: (t) => (flip(key, t[kind]), again()) }));
const skip = (m) => listed("ignoreUsers", m.author?.id ?? "none") || listed("ignoreChannels", m.channel_id) || (!!m.guild_id && listed("ignoreGuilds", m.guild_id)) || (jisr.settings.ignoreSelf && own(m)) || (jisr.settings.ignoreBots && m.author?.bot) || !!(m.flags & 64);
const remember = (m) => {
  seen.delete(m.id);
  seen.set(m.id, { id: m.id, channel_id: m.channel_id, guild_id: m.guild_id, content: m.content ?? "", author: m.author && { id: m.author.id, username: m.author.username, bot: m.author.bot }, flags: m.flags, notes: "", files: (m.attachments ?? []).map((a) => a.filename) });
  if (seen.size > KEEP) seen.delete(seen.keys().next().value);
};
// One that is not among the newest: from a channel the user opened, where Jisr keeps older ones too
const find = (id) => {
  if (!seen.has(id)) { const m = jisr.state.message(id); if (m?.id === id) remember({ guild_id: jisr.state.channel(m.channel_id)?.guild_id, ...m }); }
  return seen.get(id);
};
const keep = (m, before) => {
  log.unshift({ ...m, at: Date.now(), before });
  log.length = Math.min(log.length, 200);
};
const clock = (at) => new Date(at).toTimeString().slice(0, 5);
const where = (m) => {
  const channel = jisr.state.channel(m.channel_id), guild = jisr.state.guild(m.guild_id);
  return guild ? `${guild.name} #${channel?.name ?? "?"}` : "DM";
};
// Those of older days too, from the file
const older = (channel) => {
  if (!files()) return [];
  const known = new Set(log.filter((m) => m.before === undefined).map((m) => m.id));
  return saved.last(channel).filter((m) => !known.has(m.id)).map((m) => ({ ...m, guild_id: m.guild_id ?? jisr.state.channel(m.channel_id)?.guild_id, content: String(m.content ?? "").split(EDIT)[0], files: (m.attachments ?? []).map((a) => a.filename) }));
};
const day = (at) => (new Date(at).toDateString() === new Date().toDateString() ? clock(at) : `${new Date(at).getDate()}/${new Date(at).getMonth() + 1} ${clock(at)}`);
const open = (channel) => {
  const here = [...(channel ? log.filter((m) => m.channel_id === channel) : log), ...older(channel)].sort((a, b) => b.at - a.at);
  jisr.page(
    "Message Logs",
    here.length
      ? here.slice(0, 100).map((m) => ({
          title: `${m.before === undefined ? "🗑️" : "✏️"} ${m.author?.username ?? "?"} · ${where(m)} · ${day(m.at)}`,
          text: plain(m.before === undefined ? m.content || m.files.join(", ") || "(empty)" : `${m.before}\n→ ${m.content}`),
        }))
      : "Nothing was deleted or edited yet.",
  );
};
// Deleted ones that stay on screen, in red as the original has them
const gone = new Map();
const cleared = new Set();
const plainly = new Set(); // deleted ones shown without the red
// The file they are kept in. Jisr itself may be older than this plugin until its next start
const saved = jisr.savedMessages;
const files = () => !!saved && jisr.settings.saveDeleted;
const kept = (id) => {
  if (gone.has(id)) return gone.get(id);
  const m = files() && !cleared.has(id) ? saved.get(id) : null;
  if (!m) return;
  put(id, { channel_id: m.channel_id, guild_id: m.guild_id ?? jisr.state.channel(m.channel_id)?.guild_id, text: !!m.content });
  return gone.get(id);
};
const put = (id, m) => {
  gone.set(id, m);
  if (gone.size > 3000) gone.delete(gone.keys().next().value);
};
const filed = () => {
  if (!saved) return;
  try { files() ? saved.open() : saved.close(); } catch (err) { console.error(err); }
};
// The user's own go without a word from Discord, once it has deleted them. `keep` is what stops that
const stays = (id) => { if (cleared.has(id)) return false; const m = find(id); return !!m && jisr.settings.logDeletes && !skip(m); };
jisr.draw?.("message", (id) => (!kept(id) ? (stays(id) ? [{ keep: true }] : []) : [{ keep: true, ...(plainly.has(id) ? {} : jisr.settings.deleteStyle === "overlay" || !gone.get(id).text ? { row: "rgba(242,63,66,0.15)" } : { tint: "#f04747" }) }]));
const again = () => jisr.refresh?.("message");
// True when the message stays on screen
const removed = (id) => {
  const m = find(id);
  if (!m || !jisr.settings.logDeletes || skip(m)) return false;
  seen.delete(id);
  if (!jisr.settings.logDeletedAttachments) m.files = [];
  keep(m);
  // A picture alone has no text to be red, so its row is
  put(id, { channel_id: m.channel_id, guild_id: m.guild_id, text: !!m.content });
  jisr.keepMessage?.(id, (m.content + m.notes).slice(0, 4000));
  jisr.refresh?.("message", id);
  return true;
};
// Off the screen and out of the log: these deleted messages go for good
const clear = (ids) => {
  for (const id of ids) {
    const m = gone.get(id);
    if (!m) continue;
    gone.delete(id);
    plainly.delete(id);
    seen.delete(id);
    cleared.add(id);
    if (cleared.size > 1000) cleared.delete(cleared.values().next().value);
    for (let i = log.length; i--; ) if (log[i].id === id && log[i].before === undefined) log.splice(i, 1);
    jisr.forgetMessage?.(id);
    jisr.refresh?.("message", id);
    // Once the pages know that it no longer stays, as they would stop this too
    setTimeout(() => jisr.emit("MESSAGE_DELETE", { id, channel_id: m.channel_id, guild_id: m.guild_id }), 300);
  }
};
const goneIn = (channel) => [...gone].filter(([, m]) => m.channel_id === channel).map(([id]) => id);
// The words before an edit, off the screen and out of the log
const unedit = (id) => {
  const m = seen.get(id);
  if (!m?.notes) return;
  m.notes = "";
  for (let i = log.length; i--; ) if (log[i].id === id && log[i].before !== undefined) log.splice(i, 1);
  const whole = jisr.state.message(id);
  if (whole) jisr.emit("MESSAGE_UPDATE", { ...whole, guild_id: m.guild_id, content: m.content });
};
const edited = (id) => !gone.has(id) && !!seen.get(id)?.notes;
const clearChannel = ({ channel }) => {
  const ids = goneIn(channel), notes = [...seen.values()].filter((m) => m.channel_id === channel && m.notes && !gone.has(m.id)).map((m) => m.id);
  if (files()) saved.forgetChannel(channel);
  clear(ids);
  notes.forEach(unedit);
  for (let i = log.length; i--; ) if (log[i].channel_id === channel) log.splice(i, 1);
};
const wipe = () => {
  const window = jisr.window({
    title: "Delete Saved Messages", size: "sm",
    body: { type: "text", text: "Every deleted message Jisr saved goes for good, of all your accounts." },
    footer: [{ label: "Cancel", variant: "secondary", action: "no" }, { label: "Delete", variant: "danger", action: "yes" }],
    onAction(action) {
      window.close();
      if (action !== "yes") return;
      saved?.wipe();
      clear([...gone.keys()]);
      log.length = 0;
      jisr.toast("Deleted");
    },
  });
};
jisr.plugin({
  history: true,
  settings: {
    deleteStyle: { type: "select", title: "Delete Style", description: "The style of deleted messages", options: [{ label: "Red text", value: "text" }, { label: "Red overlay", value: "overlay" }], default: "text", onChange: again },
    logDeletes: { type: "switch", title: "Log Deletes", description: "Whether to log deleted messages", default: true, onChange: again },
    saveDeleted: { type: "switch", title: "Save Deleted Messages", description: "Keeps them in a file in the Temp folder (Temp\\Jisr), so they are still there after Discord closes. Off, no new ones are saved", default: true, onChange: () => (filed(), again()) },
    logs: { type: "open", title: "Message Logs", description: "What was deleted and edited, in all channels", onChange: () => open() },
    deleteSaved: { type: "open", title: "Delete Saved Messages", description: "Deletes that file", onChange: wipe },
    logEdits: { type: "switch", title: "Log Edits", description: "Whether to log edited messages", default: true },
    logDeletedAttachments: { type: "switch", title: "Log Deleted Attachments", description: "Whether to log deleted attachments", default: true },
    inlineEdits: { type: "switch", title: "Inline Edits", description: "Whether to display edit history as part of message content", default: true },
    ignoreBots: { type: "switch", title: "Ignore Bots", description: "Whether to ignore messages by bots", default: true, onChange: again },
    ignoreSelf: { type: "switch", title: "Ignore Self", description: "Whether to ignore messages by yourself", default: false, onChange: again },
    ignoreSelfEdits: { type: "switch", title: "Ignore Self Edits", description: "Whether to ignore edits by yourself", default: false },
    ignoreUsers: { type: "text", title: "Ignore Users", description: "Comma-separated list of user IDs to ignore", default: "", onChange: again },
    ignoreChannels: { type: "text", title: "Ignore Channels", description: "Comma-separated list of channel IDs to ignore", default: "", onChange: again },
    ignoreGuilds: { type: "text", title: "Ignore Guilds", description: "Comma-separated list of guild IDs to ignore", default: "", onChange: again },
  },
  buttons: [
    { id: "here", place: "channel-menu", label: "Deleted Messages Here", visible: ({ channel }) => log.some((m) => m.channel_id === channel) || (files() && saved.any(channel)), onPress: ({ channel }) => open(channel) },
    { id: "highlight", place: "message-menu", beside: "copy-id", hides: "delete", label: "Toggle Deleted Highlight", icon: "Eye", visible: ({ message }) => !!kept(message), onPress: ({ message }) => { plainly.delete(message) || plainly.add(message); again(); } },
    { id: "clear", place: "message-menu", beside: "copy-id", label: "Clear Message History", icon: "Retry", visible: ({ message }) => !!kept(message) || edited(message), onPress: ({ message }) => (kept(message) ? clear([message]) : unedit(message)) },
    { id: "clear-channel", place: "channel-menu", beside: "mark-read", label: "Clear Message Log", visible: ({ channel }) => log.some((m) => m.channel_id === channel) || goneIn(channel).length > 0 || (files() && saved.any(channel)), onPress: clearChannel },
    ...toggle("ignoreUsers", "user"), ...toggle("ignoreChannels", "channel")],
  events: {
    MESSAGE_CREATE(m) {
      remember(m);
      // Phoenix draws what the user sends before it comes here
      if (own(m)) setTimeout(() => jisr.refresh?.("message", m.id), 50);
    },
    MESSAGE_DELETE: (d) => (removed(d.id) ? false : undefined),
    MESSAGE_DELETE_BULK(d) {
      const ids = d.ids.filter((id) => !removed(id));
      return ids.length === d.ids.length ? undefined : ids.length ? { ...d, ids } : false;
    },
    MESSAGE_UPDATE(m) {
      const old = find(m.id);
      if (!old || typeof m.content !== "string" || m.content === old.content) return;
      const logs = jisr.settings.logEdits && !skip(old) && !(jisr.settings.ignoreSelfEdits && own(old));
      if (logs && jisr.settings.inlineEdits && old.content) old.notes += EDIT + old.content.replace(/\n/g, " ").slice(0, 300);
      const before = old.content;
      old.content = m.content;
      if (logs && before) keep(old, before);
      return { ...m, content: (m.content + old.notes).slice(0, 4000) };
    },
  },
  start: filed,
  stop: () => (jisr.keepMessage?.(), saved?.close()),
});
