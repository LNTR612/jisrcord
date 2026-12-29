// @version 1.0.0
// @permissions gateway
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const UNITS = [
  [/^(m|min|mins|minutes?|د|دقيقه|دقايق|دقائق)$/, MINUTE],
  [/^(h|hr|hrs|hours?|س|ساعه|ساعات)$/, HOUR],
  [/^(d|days?|ي|يوم|ايام)$/, DAY],
];

const load = () => jisr.storage.get("reminders") ?? [];
const save = (list) => jisr.storage.set("reminders", list);
const pad = (n) => String(n).padStart(2, "0");
function parseDelay(text) {
  const clean = text
    .toLowerCase()
    .replace(/[٠-٩]/g, digit => "٠١٢٣٤٥٦٧٨٩".indexOf(digit))
    .replace(/[أإآ]/g, "ا")
    .replace(/ة/g, "ه");
  let total = 0;
  const rest = clean.replace(/(\d+(?:\.\d+)?)\s*([a-z\u0621-\u064A]+)/g, (all, amount, unit) => {
    const known = UNITS.find(([names]) => names.test(unit));
    if (!known) return all;
    total += amount * known[1];
    return "";
  });
  return rest.trim() || total < MINUTE || total > 365 * DAY ? null : total;
}

function when(at) {
  const d = new Date(at), days = Math.round((new Date(at).setHours(0, 0, 0, 0) - new Date().setHours(0, 0, 0, 0)) / DAY);
  return `${days === 0 ? "اليوم" : days === 1 ? "بكرة" : `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
function tomorrow() {
  const d = new Date();
  d.setDate(d.getDate() + 1);
  return d.setHours(Math.min(23, Math.max(0, Number(jisr.settings.morning) || 0)), 0, 0, 0);
}
function add(at, about, link) {
  const id = (jisr.storage.get("next") ?? 0) + 1;
  jisr.storage.set("next", id);
  save([...load(), { id, at, about, link }].sort((a, b) => a.at - b.at));
  return `⏰ أذكرك ${when(at)}`;
}
const about = ({ message, channel }) => {
  const m = jisr.state.message(message), who = m?.author?.global_name || m?.author?.username;
  const text = m?.content?.replace(/\s+/g, " ").slice(0, 200) || "رسالة بدون نص";
  return [who ? `${who}: ${text}` : text, `https://discord.com/channels/${jisr.state.channel(channel)?.guild_id ?? "@me"}/${channel}/${message}`];
};
const later = (ms) => (t) => jisr.toast(add(Date.now() + ms, ...about(t)));
function due() {
  const now = Date.now(), list = load(), over = list.filter((r) => r.at <= now);
  if (!over.length) return;
  save(list.filter((r) => r.at > now)); // first, so none comes twice
  // A page stays until it is closed, where a notice could be missed
  jisr.page("⏰ تذكير", over.map((r) => ({ title: now - r.at > 5 * MINUTE ? when(r.at) : null, text: [r.about, r.link].filter(Boolean).join("\n") })));
}
jisr.plugin({
  history: true,
  settings: { morning: { type: "number", title: "Tomorrow means", description: "ساعة التذكير لما تختار بكرة، من 0 إلى 23", default: 10, min: 0, max: 23 } },
  buttons: [{ id: "remind", place: "message-menu", label: "Remind me", items: [
    { id: "10m", label: "In 10 minutes", onPress: later(10 * MINUTE) }, { id: "1h", label: "In 1 hour", onPress: later(HOUR) },
    { id: "3h", label: "In 3 hours", onPress: later(3 * HOUR) }, { id: "day", label: "Tomorrow", onPress: (t) => jisr.toast(add(tomorrow(), ...about(t))) },
  ] }],
  commands: [
    { name: "remind", description: "<20m أو 2h أو 1d> <النص> يذكرك بعدين · Reminds you later", run(text) {
      // As many words as still read as a time, like 1d 6h
      const words = text.split(/\s+/);
      for (let n = Math.min(words.length - 1, 6); n > 0; n--) { const ms = parseDelay(words.slice(0, n).join(" ")); if (ms) return add(Date.now() + ms, words.slice(n).join(" ")); }
      return "مثال: remind 20m أكلم أحمد";
    } },
    { name: "reminders", description: "تذكيراتك، و`reminders cancel 3` يلغي واحد · Your reminders", run(text) {
      const id = Number(/^cancel (\d+)$/.exec(text)?.[1]);
      if (id) return load().some((r) => r.id === id) ? (save(load().filter((r) => r.id !== id)), `انلغى #${id}`) : `ما فيه #${id}`;
      return load().map((r) => `#${r.id} ${when(r.at)}: ${r.about.slice(0, 80)}${r.link ? ` ${r.link}` : ""}`).join("\n") || "ما عندك تذكيرات";
    } },
  ],
  start: () => void setInterval(due, 5000),
});
