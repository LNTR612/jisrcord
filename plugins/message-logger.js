// @version 1.1.0
// @default on
// @permissions gateway
const KEEP = 1500; // messages remembered, newest last
const seen = new Map();
const log = [];
const TRASH = "\n-# 🗑️ deleted", EDIT = "\n-# ✏️ was: ";
const own = (m) => m.author?.id === jisr.state.me()?.id;
const skip = (m) => (jisr.settings.ignoreSelf && own(m)) || (jisr.settings.ignoreBots && m.author?.bot) || !!(m.flags & 64);
const remember = (m) => {
  seen.delete(m.id);
  seen.set(m.id, { id: m.id, channel_id: m.channel_id, guild_id: m.guild_id, content: m.content ?? "", author: m.author && { id: m.author.id, username: m.author.username, bot: m.author.bot }, flags: m.flags, notes: "", files: (m.attachments ?? []).map((a) => a.filename) });
  if (seen.size > KEEP) seen.delete(seen.keys().next().value);
};
const update = (m, note) => {
  m.notes += note;
  jisr.emit("MESSAGE_UPDATE", { id: m.id, channel_id: m.channel_id, guild_id: m.guild_id, content: (m.content + m.notes).slice(0, 4000) });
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
const open = () =>
  jisr.page(
    "Message Logs",
    log.length
      ? log.slice(0, 100).map((m) => ({
          title: `${m.before === undefined ? "🗑️" : "✏️"} ${m.author?.username ?? "?"} · ${where(m)} · ${clock(m.at)}`,
          text: m.before === undefined ? m.content || m.files.join(", ") || "(empty)" : `${m.before}\n→ ${m.content}`,
        }))
      : "Nothing was deleted or edited since Discord started.",
  );
// True when the message stays on screen
const removed = (id) => {
  const m = seen.get(id);
  if (!m || !jisr.settings.deletes || skip(m)) return false;
  seen.delete(id);
  keep(m);
  update(m, TRASH);
  return true;
};
jisr.plugin({
  settings: {
    deletes: { type: "switch", title: "Keep deleted messages", description: "", default: true },
    edits: { type: "switch", title: "Show what was edited", description: "", default: true },
    ignoreSelf: { type: "switch", title: "Ignore your own", description: "", default: true },
    ignoreBots: { type: "switch", title: "Ignore bots", description: "", default: false },
  },
  buttons: [{ id: "logs", place: "titlebar", label: "Message Logs", onPress: open, icon: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill-rule="evenodd" clip-rule="evenodd" d="M21 21.93V2.07a1 1 0 0 0-1.27-.97l-2.5.7a3 3 0 0 1-1.46.04l-3.12-.7a3 3 0 0 0-1.3 0l-3.12.7a3 3 0 0 1-1.45-.04l-2.51-.7A1 1 0 0 0 3 2.07v19.86a1 1 0 0 0 1.27.97l2.5-.7a3 3 0 0 1 1.46-.04l3.12.7a3 3 0 0 0 1.3 0l3.12-.7a3 3 0 0 1 1.45.04l2.51.7a1 1 0 0 0 1.27-.97ZM7 8a1 1 0 0 1 1-1h8a1 1 0 1 1 0 2H8a1 1 0 0 1-1-1Zm1 3a1 1 0 0 0 0 2h8a1 1 0 1 0 0-2H8Zm-1 5a1 1 0 0 1 1-1h3a1 1 0 0 1 0 2H8a1 1 0 0 1-1-1Zm8-1a1 1 0 0 0 0 2h1a1 1 0 1 0 0-2h-1Z"/></svg>` }],
  commands: [
    {
      name: "deleted",
      description: "The last messages deleted in this channel",
      run: (_, { channel }) => log.filter((m) => m.before === undefined && m.channel_id === channel).slice(0, 10).map((m) => `<@${m.author?.id}> <t:${Math.floor(m.at / 1000)}:R>: ${m.content.slice(0, 300) || m.files.join(", ") || "(empty)"}`).join("\n") || "Nothing was deleted here since Discord started.",
    },
  ],
  events: {
    MESSAGE_CREATE: (m) => void remember(m),
    MESSAGE_DELETE: (d) => (removed(d.id) ? false : undefined),
    MESSAGE_DELETE_BULK(d) {
      const ids = d.ids.filter((id) => !removed(id));
      return ids.length === d.ids.length ? undefined : ids.length ? { ...d, ids } : false;
    },
    MESSAGE_UPDATE(m) {
      const old = seen.get(m.id);
      if (!old || typeof m.content !== "string" || m.content === old.content) return;
      if (jisr.settings.edits && !skip(old) && old.content) old.notes += EDIT + old.content.replace(/\n/g, " ").slice(0, 300);
      const before = old.content;
      old.content = m.content;
      if (jisr.settings.edits && !skip(old) && before) keep(old, before);
      return { ...m, content: (m.content + old.notes).slice(0, 4000) };
    },
  },
});
