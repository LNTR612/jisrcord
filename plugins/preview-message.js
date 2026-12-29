// @version 1.1.0
// @permissions gateway messages rest
// While it is on, what you send opens here first, and goes out only when you say so
let on = false;
const send = async (channel, content) => { const r = await jisr.rest.post(`/channels/${channel}/messages`, { content }); return r.ok ? "انرسلت" : `Discord: HTTP ${r.status}`; };
jisr.plugin({
  buttons: [{ id: "preview", place: "titlebar", icon: "ChatEye", label: () => (on ? "Preview Messages: on" : "Preview Messages: off"), active: () => on, onPress: () => void (on = !on) }],
  beforeMessage(m) {
    // Files and replies would be lost
    if (!on || !m.content || m.attachments?.length || m.sticker_ids?.length || m.message_reference) return;
    const { channel_id, content } = m;
    jisr.reply(channel_id, content);
    jisr.page("Preview", [{ text: content, buttons: [{ label: "Send It", onPress: () => send(channel_id, content) }] }]);
    return false;
  },
});
