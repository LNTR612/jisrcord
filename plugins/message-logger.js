// @version 2.1.0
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
const open = (channel) => {
  const here = channel ? log.filter((m) => m.channel_id === channel) : log;
  jisr.page(
    "Message Logs",
    here.length
      ? here.slice(0, 100).map((m) => ({
          title: `${m.before === undefined ? "🗑️" : "✏️"} ${m.author?.username ?? "?"} · ${where(m)} · ${clock(m.at)}`,
          text: plain(m.before === undefined ? m.content || m.files.join(", ") || "(empty)" : `${m.before}\n→ ${m.content}`),
        }))
      : "Nothing was deleted or edited since Discord started.",
  );
};
// Deleted ones that stay on screen, in red as the original has them
const gone = new Map();
const cleared = new Set();
// The user's own go without a word from Discord, once it has deleted them. `keep` is what stops that
const stays = (id) => { if (cleared.has(id)) return false; const m = find(id); return !!m && jisr.settings.logDeletes && !skip(m); };
jisr.draw?.("message", (id) => (!gone.has(id) ? (stays(id) ? [{ keep: true }] : []) : [{ keep: true, ...(jisr.settings.deleteStyle === "overlay" || !gone.get(id).text ? { row: "rgba(242,63,66,0.15)" } : { tint: "#f04747" }) }]));
const again = () => jisr.refresh?.("message");
// True when the message stays on screen
const removed = (id) => {
  const m = find(id);
  if (!m || !jisr.settings.logDeletes || skip(m)) return false;
  seen.delete(id);
  if (!jisr.settings.logDeletedAttachments) m.files = [];
  keep(m);
  // A picture alone has no text to be red, so its row is
  gone.set(id, { channel_id: m.channel_id, guild_id: m.guild_id, text: !!m.content });
  if (gone.size > 500) gone.delete(gone.keys().next().value);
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
const clearAll = (id, place, visible) => ({ id, place, label: "Clear All Deleted Here", visible, onPress: ({ channel }) => clear(goneIn(channel)) });
jisr.plugin({
  history: true,
  settings: {
    deleteStyle: { type: "select", title: "Delete Style", description: "The style of deleted messages", options: [{ label: "Red text", value: "text" }, { label: "Red overlay", value: "overlay" }], default: "text", onChange: again },
    logDeletes: { type: "switch", title: "Log Deletes", description: "Whether to log deleted messages", default: true, onChange: again },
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
  buttons: [{ id: "logs", place: "titlebar", label: "Message Logs", onPress: () => open(), icon: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill-rule="evenodd" clip-rule="evenodd" d="M21 21.93V2.07a1 1 0 0 0-1.27-.97l-2.5.7a3 3 0 0 1-1.46.04l-3.12-.7a3 3 0 0 0-1.3 0l-3.12.7a3 3 0 0 1-1.45-.04l-2.51-.7A1 1 0 0 0 3 2.07v19.86a1 1 0 0 0 1.27.97l2.5-.7a3 3 0 0 1 1.46-.04l3.12.7a3 3 0 0 0 1.3 0l3.12-.7a3 3 0 0 1 1.45.04l2.51.7a1 1 0 0 0 1.27-.97ZM7 8a1 1 0 0 1 1-1h8a1 1 0 1 1 0 2H8a1 1 0 0 1-1-1Zm1 3a1 1 0 0 0 0 2h8a1 1 0 1 0 0-2H8Zm-1 5a1 1 0 0 1 1-1h3a1 1 0 0 1 0 2H8a1 1 0 0 1-1-1Zm8-1a1 1 0 0 0 0 2h1a1 1 0 1 0 0-2h-1Z"/></svg>` },
    { id: "here", place: "channel-menu", label: "Deleted Messages Here", visible: ({ channel }) => log.some((m) => m.channel_id === channel), onPress: ({ channel }) => open(channel) },
    { id: "clear", place: "message-menu", label: "Clear Deleted Message", visible: ({ message }) => gone.has(message), onPress: ({ message }) => clear([message]) },
    clearAll("clear-all", "message-menu", ({ message }) => gone.has(message)), clearAll("clear-channel", "channel-menu", ({ channel }) => goneIn(channel).length > 0), ...toggle("ignoreUsers", "user"), ...toggle("ignoreChannels", "channel")],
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
  stop: () => jisr.keepMessage?.(),
});
