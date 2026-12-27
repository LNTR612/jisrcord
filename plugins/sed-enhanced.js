// @version 1.0.0
// @permissions gateway messages rest
const mine = new Map();
jisr.plugin({
  beforeMessage(m) {
    const [, from, to, flags] = /^s\/((?:\\.|[^\/\\])+)\/((?:\\.|[^\/\\])*)\/?([gi]*)$/.exec(m.content ?? "") ?? [];
    const old = mine.get(m.channel_id);
    if (!from || !old) return;
    let content;
    try { content = old.content.replace(new RegExp(from, flags), to.replace(/\\\//g, "/")); } catch { return; }
    if (content && content !== old.content) jisr.rest.patch(`/channels/${m.channel_id}/messages/${old.id}`, { content }).then((r) => r.ok || jisr.toast(`Discord answered ${r.status}`)).catch((err) => console.error(err));
    return false;
  },
  events: {
    MESSAGE_CREATE: (m) => void (m.author?.id === jisr.state.me()?.id && !(m.flags & 64) && mine.set(m.channel_id, { id: m.id, content: m.content })),
    MESSAGE_UPDATE: (m) => void (mine.get(m.channel_id)?.id === m.id && m.content && (mine.get(m.channel_id).content = m.content)),
    MESSAGE_DELETE: (m) => void (mine.get(m.channel_id)?.id === m.id && mine.delete(m.channel_id)),
  },
});
