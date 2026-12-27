// @version 1.0.0
// @default on
// @permissions gateway rest
// Unread channels, from what Discord says at sign-in and every message since
const last = new Map(); // channel -> newest message
const read = new Map(); // channel -> newest one read
const newer = (a, b) => a && BigInt(a) > BigInt(b || 0);
const note = (c) => newer(c?.last_message_id, last.get(c?.id)) && last.set(c.id, c.last_message_id);
const unread = () => [...last].filter(([id, m]) => newer(m, read.get(id))).map(([channel_id, message_id]) => ({ channel_id, message_id, read_state_type: 0 }));
let busy = false;
async function readAll() {
  if (busy) return;
  busy = true;
  try {
    const all = unread();
    // Discord takes a hundred at a time
    for (let i = 0; i < all.length; i += 100) {
      const res = await jisr.rest.post("/read-states/ack-bulk", { read_states: all.slice(i, i + 100) });
      if (!res.ok) throw new Error(`Discord answered ${res.status}`);
      for (const r of all.slice(i, i + 100)) read.set(r.channel_id, r.message_id);
      if (i + 100 < all.length) await jisr.sleep(1000);
    }
    jisr.toast(all.length ? "كل شي صار مقروء" : "ما فيه شي غير مقروء");
  } catch (err) {
    jisr.toast(`ما ضبط: ${err.message}`);
  } finally {
    busy = false;
  }
}
jisr.plugin({
  buttons: [{ id: "read", place: "servers", icon: "DoubleCheckmark", label: () => (busy ? "Reading..." : "Read All"), onPress: readAll }],
  commands: [{ name: "readall", description: "Mark everything as read", run: readAll }],
  events: {
    READY(d) {
      for (const g of d.guilds ?? []) for (const c of [...(g.channels ?? []), ...(g.threads ?? [])]) note(c);
      for (const c of d.private_channels ?? []) note(c);
      for (const r of d.read_state?.entries ?? []) if (!r.read_state_type) read.set(r.id, r.last_message_id);
    },
    GUILD_CREATE: (g) => void (g.channels ?? []).forEach(note),
    MESSAGE_CREATE(m) {
      if (m.flags & 64) return;
      last.set(m.channel_id, m.id);
      if (m.author?.id === jisr.state.me()?.id) read.set(m.channel_id, m.id);
    },
    MESSAGE_ACK: (a) => void read.set(a.channel_id, a.message_id),
  },
});
