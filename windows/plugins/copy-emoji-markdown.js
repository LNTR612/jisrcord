// @version 1.1.0
// @permissions gateway rest
async function read({ channel, message }) {
  const res = await jisr.rest.get(`/channels/${channel}/messages?limit=1&around=${message}`);
  const m = res.ok && res.json().find((x) => x.id === message);
  if (!m) jisr.toast(`ما قدرت أقرأ الرسالة (${res.status})`);
  return m;
}
jisr.plugin({ settings: { copyUnicode: { type: "switch", title: "Copy Unicode", description: "Copy the raw unicode character instead of :name: for default emojis (👽)", default: true } }, buttons: [{ id: "copy", place: "message-menu", label: "Copy Emoji Markdown", async onPress(target) {
  const m = await read(target), found = m && [...new Set(m.content.match(jisr.settings.copyUnicode ? /<a?:\w+:\d+>|\p{Extended_Pictographic}(?:\ufe0f|\u200d\p{Extended_Pictographic})*/gu : /<a?:\w+:\d+>/g) ?? [])];
  if (!m) return;
  if (!found.length) return jisr.toast("ما فيه إيموجي");
  jisr.copy(found.join(" "));
  jisr.toast("انتسخ");
} }] });
