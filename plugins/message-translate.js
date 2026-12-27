// @version 1.0.0
// @permissions gateway fetch
const ids = () => String(jisr.settings.channels ?? "").match(/\d{15,20}/g) ?? [];
// MyMemory takes 500 bytes at a time, and 5000 characters a day
async function translate(text, to) {
  let part = text;
  while (encodeURIComponent(part).replace(/%../g, "x").length > 500) part = part.slice(0, -20);
  const res = await jisr.fetch(`https://api.mymemory.translated.net/get?q=${encodeURIComponent(part)}&langpair=${encodeURIComponent(`Autodetect|${to}`)}`);
  if (!res.ok) throw new Error(`MyMemory answered ${res.status}`);
  const out = res.json();
  if (/DISTINCT LANGUAGES/.test(out.responseDetails)) return text; // already in that language
  if (out.quotaFinished) throw new Error("Today's free translations are used up.");
  if (Number(out.responseStatus) !== 200) throw new Error(out.responseDetails || "It could not be translated.");
  return out.responseData.translatedText + (part.length < text.length ? "…" : "");
}
async function show(m) {
  const text = await translate(m.content, jisr.settings.to);
  if (text !== m.content) jisr.emit("MESSAGE_UPDATE", { ...m, content: `${m.content}\n-# 🌐 ${text.replace(/\n+/g, " ")}` });
}
jisr.plugin({
  settings: { channels: { type: "lines", title: "Channels", description: "آيدي الروم في كل سطر. رسايل هالرومات تروح لخدمة MyMemory", default: "" }, to: { type: "text", title: "Your language", description: "", default: "ar" } },
  events: { MESSAGE_CREATE: (m) => void (m.content && !(m.flags & 64) && m.author?.id !== jisr.state.me()?.id && ids().includes(m.channel_id) && show(m).catch((err) => console.warn(err))) },
});
