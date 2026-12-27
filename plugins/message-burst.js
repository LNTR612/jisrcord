// @version 1.0.0
// @permissions gateway messages rest
const last = new Map(); // channel -> the newest message there
jisr.plugin({
  settings: { seconds: { type: "number", title: "Seconds", description: "كم ثانية تعتبر متتالية", default: 3 }, space: { type: "switch", title: "Join with a space", description: "بدل سطر جديد", default: false } },
  beforeMessage(m) {
    const l = last.get(m.channel_id);
    if (!l?.mine || l.files || m.message_reference || m.attachments?.length || m.sticker_ids?.length || !m.content || Date.now() - l.at > jisr.settings.seconds * 1000) return;
    const content = l.content + (jisr.settings.space ? " " : "\n") + m.content;
    if (content.length > 2000) return;
    last.set(m.channel_id, { ...l, content, at: Date.now() });
    const { channel_id } = m;
    jisr.rest.patch(`/channels/${channel_id}/messages/${l.id}`, { content }).then((r) => r.ok || jisr.rest.post(`/channels/${channel_id}/messages`, { content: m.content })).catch((err) => console.error(err));
    return false;
  },
  events: {
    MESSAGE_CREATE: (m) => void (m.flags & 64 || last.set(m.channel_id, { id: m.id, content: m.content, at: Date.now(), mine: m.author?.id === jisr.state.me()?.id, files: !!m.attachments?.length })),
    MESSAGE_DELETE: (d) => void (last.get(d.channel_id)?.id === d.id && last.delete(d.channel_id)),
  },
});
