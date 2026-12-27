// @version 1.0.0
// @default on
// @permissions gateway rest
const MUTED = { muted: true, mute_config: { end_time: null, selected_time_window: -1 } };
const check = (res) => {
  if (!res.ok) throw new Error(`Discord answered ${res.status}`);
};
let busy = false, sure = 0;
async function muteAll() {
  if (busy) return;
  const ids = jisr.state.guilds().map((g) => g.id);
  // It changes every server at once, so one stray press isn't enough
  if (Date.now() - sure > 4000) {
    sure = Date.now();
    setTimeout(jisr.redraw, 4100);
    return jisr.toast(`اضغط مرة ثانية عشان تكتم ${ids.length} سيرفر`);
  }
  sure = 0;
  busy = true;
  try {
    check(await jisr.rest.patch("/users/@me/guilds/settings", { guilds: Object.fromEntries(ids.map((id) => [id, MUTED])) }));
    jisr.toast(`انكتم ${ids.length} سيرفر`);
  } catch (err) {
    jisr.toast(`ما ضبط: ${err.message}`);
  } finally {
    busy = false;
  }
}
const seen = new Set();
jisr.plugin({
  settings: { auto: { type: "switch", title: "Mute new servers", description: "يكتم أي سيرفر تدخله من الحين", default: false } },
  buttons: [{ id: "mute", place: "servers", icon: "BellSlash", label: () => (busy ? "Muting..." : Date.now() - sure < 4000 ? "Sure?" : "Mute All"), onPress: muteAll }],
  events: {
    GUILD_CREATE(g) {
      if (!jisr.settings.auto || seen.has(g.id) || !(Math.abs(Date.now() - Date.parse(g.joined_at)) < 120000)) return;
      seen.add(g.id);
      jisr.rest.patch(`/users/@me/guilds/${g.id}/settings`, MUTED).then(check).catch((err) => console.error(err));
    },
  },
});
