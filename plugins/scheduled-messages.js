// @version 1.0.0
// @permissions gateway rest
const UNITS = { s: 1e3, m: 6e4, h: 36e5, d: 864e5 };
const all = () => jisr.storage.get("messages") ?? [];
const save = (list) => jisr.storage.set("messages", list);
let busy = false;
async function check() {
  if (busy || !jisr.state.session()) return;
  busy = true;
  try {
    for (const m of all().filter((m) => m.at <= Date.now())) {
      save(all().filter((x) => x.id !== m.id)); // first, so it can never be sent twice
      const r = await jisr.rest.post(`/channels/${m.channel}/messages`, { content: m.content });
      if (!r.ok) jisr.toast(`ما انرسلت الرسالة المجدولة (${r.status}): ${m.content.slice(0, 60)}`);
    }
  } finally { busy = false; }
}
jisr.plugin({
  commands: [
    { name: "schedule", description: "<10m | 2h | 18:30> <text>", run(text, { channel }) {
      const [, when, content] = /^(\S+)\s+([^]+)$/.exec(text) ?? [];
      const wait = /^(\d+)([smhd])$/.exec(when ?? ""), clock = /^(\d{1,2}):(\d{2})$/.exec(when ?? "");
      let at = 0;
      if (wait) at = Date.now() + wait[1] * UNITS[wait[2]];
      else if (clock && clock[1] < 24 && clock[2] < 60) {
        const d = new Date();
        d.setHours(Number(clock[1]), Number(clock[2]), 0, 0);
        at = d <= Date.now() ? d.getTime() + 864e5 : d.getTime();
      }
      if (!at) return "Like this: `schedule 10m hello` or `schedule 18:30 hello`";
      const id = (jisr.storage.get("next") ?? 0) + 1;
      jisr.storage.set("next", id);
      save([...all(), { id, channel, content: content.slice(0, 2000), at }]);
      return `🕒 #${id} goes out <t:${Math.floor(at / 1000)}:R>, if Discord is open. Otherwise when you next open it.`;
    } },
    { name: "scheduled", description: "Lists them. `scheduled cancel 3` removes one.", run(text) {
      const id = Number(/^cancel (\d+)$/.exec(text)?.[1]);
      if (id) return all().some((m) => m.id === id) ? (save(all().filter((m) => m.id !== id)), `Cancelled #${id}.`) : `There is no #${id}.`;
      return all().map((m) => `#${m.id} <t:${Math.floor(m.at / 1000)}:R> <#${m.channel}>: ${m.content.slice(0, 80)}`).join("\n") || "Nothing scheduled.";
    } },
  ],
  start: () => void setInterval(check, 1000),
});
