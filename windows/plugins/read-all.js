// @version 3.1.0
// @default on
// @permissions gateway rest
let busy = false;
let missed = []; // what Discord refused last time, though it is off the screen
// For what Discord's own button left, or when it can't be pressed. Discord takes a hundred at a time
async function send(all) {
  const failed = [];
  for (let i = 0; i < all.length; i += 100) {
    const some = all.slice(i, i + 100);
    let res = await jisr.rest.post("/read-states/ack-bulk", { read_states: some });
    for (let tries = 0; res.status === 429 && tries < 5; tries++) {
      await jisr.sleep(Math.min(Number(res.headers["retry-after"]) || 5, 60) * 1000);
      res = await jisr.rest.post("/read-states/ack-bulk", { read_states: some });
    }
    if (!res.ok) {
      console.warn(`Discord answered ${res.status} for ${some.length} channels`);
      failed.push(...some);
    }
  }
  return failed;
}
async function readAll() {
  if (busy) return;
  busy = true;
  try {
    // What is unread now. A message that comes while this runs is a new one, and stays
    const unread = jisr.state.unreadServers(), servers = Object.keys(unread);
    if (!servers.length && !missed.length) return jisr.toast("ما فيه سيرفر غير مقروء");
    const now = new Set(Object.values(unread).flat().map((c) => `${c.channel_id} ${c.message_id}`));
    const left = () => Object.values(jisr.state.unreadServers()).flat().filter((c) => now.has(`${c.channel_id} ${c.message_id}`));
    try {
      // The same as right click > Mark As Read on every server
      jisr.markRead(servers);
      for (let last = now.size, still = 0; still < 4; ) {
        await jisr.sleep(500);
        const more = left().length;
        if (!more) break;
        still = more < last ? 0 : still + 1;
        last = more;
      }
    } catch (err) {
      console.warn(`Discord's own button can't be pressed: ${err.message}`);
    }
    const rest = left();
    const byButton = now.size - rest.length;
    // Off the screen at once, all of them, as the original does. Then Discord hears it
    for (const [i, { channel_id, message_id }] of rest.entries()) {
      if (i % 200 === 199) await jisr.sleep(1); // a plugin gets a second at a time
      jisr.emit("MESSAGE_ACK", { channel_id, message_id, version: 0, mention_count: 0 });
    }
    missed = await send(rest.concat(missed));
    const failed = missed.length;
    console.log(`Read ${servers.length} servers: ${byButton} channels by Discord's button, ${rest.length} by Jisr, ${failed} failed`);
    jisr.toast(failed ? `بقي ${failed} روم ما انقرت، جرب بعد شوي` : `انقرت كل السيرفرات (${servers.length})`);
  } catch (err) {
    jisr.toast(`ما ضبط: ${err.message}`);
  } finally {
    busy = false;
  }
}
jisr.plugin({
  settings: { compact: { type: "boolean", name: "Compact", description: "زر نص صغير بدل الأيقونة · Show a small text button instead of a server list icon", default: false } },
  buttons: [{ id: "read", place: "servers", icon: () => (jisr.settings.compact ? null : "DoubleCheckmark"), label: () => (busy ? "Reading..." : "Read All"), onPress: readAll }],
});
