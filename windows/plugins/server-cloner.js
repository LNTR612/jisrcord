// @version 1.1.0
// @permissions gateway rest fetch
const TEXT = 0, VOICE = 2, CATEGORY = 4, NEWS = 5, STAGE = 13, FORUM = 15, MEDIA = 16, KINDS = [TEXT, VOICE, CATEGORY, NEWS, STAGE, FORUM, MEDIA];
const VIEW = 1n << 10n, ADMIN = 1n << 3n, MANAGE = 1n << 5n, HIDDEN = 1 << 17, BITRATES = [96000, 128000, 256000, 384000];
let running = null, sure = null; // { stopped }, and the press that waits for a second one
class Stopped extends Error {}
async function ask(method, path, body) {
  for (;;) {
    if (running?.stopped) throw new Stopped("وقف. اللي انتسخ يبقى في السيرفر");
    const res = body === undefined ? await jisr.rest[method](path) : await jisr.rest[method](path, body);
    if (res.ok) return res.text ? res.json() : null;
    const said = (() => { try { return JSON.parse(res.text); } catch { return {}; } })();
    if (res.status !== 429) throw new Error(said.message ?? `HTTP ${res.status}`);
    if (!(said.retry_after >= 0 && said.retry_after <= 60)) throw new Stopped("Discord يطلب منك تنتظر. جرب بعدين");
    await jisr.sleep(said.retry_after * 1000 + 200);
  }
}
const given = (o) => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined && v !== null));
const mine = () => jisr.state.guilds().filter((g) => {
  if (g.owner_id === jisr.state.me()?.id) return true;
  const { all = [], mine = [] } = jisr.state.roles(g.id) ?? {};
  return (all.filter((r) => r.id === g.id || mine.includes(r.id)).reduce((sum, r) => sum | BigInt(r.permissions ?? 0), 0n) & (ADMIN | MANAGE)) !== 0n;
});
async function channelsOf(id) {
  if (!jisr.settings.channels) return [];
  const all = await ask("get", `/guilds/${id}/channels`);
  // Discord doesn't send the real names of these
  if (jisr.settings.hidden) for (const c of jisr.state.channels(id)) if (c.flags & HIDDEN && !all.some((x) => x.id === c.id)) all.push({ ...c, name: "", permission_overwrites: [{ id, type: 0, allow: "0", deny: String(VIEW) }] });
  const list = all.filter((c) => KINDS.includes(c.type)).sort((a, b) => (a.type !== CATEGORY) - (b.type !== CATEGORY) || a.position - b.position || (BigInt(a.id) < BigInt(b.id) ? -1 : 1));
  let n = 0;
  for (const c of list) c.name ||= `hidden-${++n}`;
  return list;
}
async function iconOf(server) {
  if (!jisr.settings.icon || !server.icon) return undefined;
  const res = await jisr.fetch(`https://cdn.discordapp.com/icons/${server.id}/${server.icon}.png?size=512`, { base64: true });
  if (!res.ok) throw new Error("ما تحملت صورة السيرفر");
  return `data:image/png;base64,${res.base64}`;
}
const roleBody = (r, id) => given({ id, name: r.name, color: r.color, hoist: r.hoist, mentionable: r.mentionable, permissions: r.permissions });
/** `to` is { community, bitrate, roles, channels }: what the target allows, and old ids to new ones. */
function channelBody(c, to, id) {
  const type = to.community ? c.type : { [NEWS]: TEXT, [STAGE]: VOICE, [MEDIA]: FORUM }[c.type] ?? c.type, vocal = [VOICE, STAGE].includes(c.type), forum = [FORUM, MEDIA].includes(c.type);
  return given({
    id, type, name: c.name, parent_id: to.channels.get(c.parent_id),
    // Only roles: a person may not be in the other server
    permission_overwrites: jisr.settings.roles && jisr.settings.permissions ? (c.permission_overwrites ?? []).filter((o) => o.type === 0 && to.roles.has(o.id)).map((o) => ({ id: to.roles.get(o.id), type: 0, allow: o.allow, deny: o.deny })) : [],
    nsfw: c.nsfw, topic: c.topic || undefined, rate_limit_per_user: c.rate_limit_per_user || undefined, default_auto_archive_duration: c.default_auto_archive_duration, default_thread_rate_limit_per_user: c.default_thread_rate_limit_per_user,
    ...(vocal && { bitrate: c.bitrate && Math.min(c.bitrate, to.bitrate), user_limit: c.user_limit && (type === VOICE ? Math.min(c.user_limit, 99) : c.user_limit), rtc_region: c.rtc_region, video_quality_mode: c.video_quality_mode }),
    ...(forum && { available_tags: c.available_tags?.map((t) => given({ name: t.name, moderated: !!t.moderated, emoji_name: t.emoji_id ? undefined : t.emoji_name })), default_sort_order: c.default_sort_order, default_forum_layout: c.default_forum_layout }),
  });
}
const copied = (server) => (jisr.settings.roles ? server.roles.filter((r) => !r.managed && r.id !== server.id).sort((a, b) => b.position - a.position) : []);
async function toNew(server, channels, icon) {
  const every = jisr.settings.roles ? [server.roles.find((r) => r.id === server.id), ...copied(server).reverse()].filter(Boolean) : [];
  const to = { community: false, bitrate: BITRATES[0], roles: new Map(every.map((r, i) => [r.id, String(i)])), channels: new Map(channels.map((c, i) => [c.id, String(i + 1)])) };
  await ask("post", "/guilds", given({ name: server.name, icon, roles: every.length ? every.map((r) => roleBody(r, to.roles.get(r.id))) : undefined, channels: channels.map((c) => channelBody(c, to, to.channels.get(c.id))) }));
  return "انتسخ السيرفر";
}
async function toExisting(server, channels, icon, target) {
  const there = await ask("get", `/guilds/${target}`), roles = copied(server), everyone = jisr.settings.roles && server.roles.find((r) => r.id === server.id);
  const to = { community: (there.features ?? []).includes("COMMUNITY"), bitrate: BITRATES[Math.min(there.premium_tier ?? 0, 3)], roles: new Map([[server.id, target]]), channels: new Map() };
  const total = roles.length + channels.length;
  let done = 0, failed = 0;
  const step = async (method, path, body) => {
    try { return await ask(method, path, body); } catch (err) {
      if (err instanceof Stopped) throw err;
      failed++;
      console.warn(`${body.name ?? path}: ${err.message}`);
    } finally { if (++done % 15 === 0) jisr.toast(`جاري النسخ: ${Math.min(done, total)} من ${total}`); }
  };
  if (jisr.settings.name || icon) await step("patch", `/guilds/${target}`, given({ name: jisr.settings.name ? server.name : undefined, icon }));
  if (everyone) await step("patch", `/guilds/${target}/roles/${target}`, { permissions: everyone.permissions });
  for (const r of roles) { const made = await step("post", `/guilds/${target}/roles`, roleBody(r)); if (made?.id) to.roles.set(r.id, made.id); }
  for (const c of channels) { const made = await step("post", `/guilds/${target}/channels`, channelBody(c, to)); if (made?.id) to.channels.set(c.id, made.id); }
  return failed ? `خلص، بس ${failed} ما انتسخت` : "انتسخ السيرفر";
}
async function clone(source, target) {
  const key = `${source}>${target}`, from = jisr.state.guild(source)?.name;
  if (running) return jisr.toast("فيه نسخ شغال. توقفه من كليك يمين على أي سيرفر");
  // It makes many things at once, so one stray press isn't enough
  if (sure?.key !== key || Date.now() - sure.at > 15000) {
    sure = { key, at: Date.now() };
    return jisr.toast(target === "new" ? `بينشئ سيرفر جديد نسخة من ${from}. اضغط نفس الخيار مرة ثانية خلال 15 ثانية` : `بيضيف رتب ورومات ${from} إلى ${jisr.state.guild(target)?.name}${jisr.settings.name || jisr.settings.icon ? "، ويغير اسمه وصورته" : ""}. اضغط نفس الخيار مرة ثانية خلال 15 ثانية`);
  }
  sure = null;
  running = { stopped: false };
  jisr.toast(`جاري نسخ ${from}`);
  try {
    const server = await ask("get", `/guilds/${source}`), channels = await channelsOf(source), icon = await iconOf(server);
    jisr.toast(target === "new" ? await toNew(server, channels, icon) : await toExisting(server, channels, icon, target));
  } catch (err) { jisr.toast(`ما كمل النسخ: ${err.message}`); } finally { running = null; }
}
const pick = (title, description) => ({ type: "switch", title, description, default: true });
jisr.plugin({
  settings: {
    name: pick("Name", "اسم السيرفر"), icon: pick("Icon", "صورته، والمتحركة تنتسخ ثابتة"), roles: pick("Roles", "الأسماء والألوان والترتيب والصلاحيات، بدون رتب البوتات"), channels: pick("Channels", "الفئات والرومات بإعداداتها، بدون الرسايل"),
    hidden: pick("Hidden channels", "الرومات اللي ما تشوفها، باسم hidden-1 و hidden-2"), permissions: pick("Channel permissions", "مين يشوف كل روم ويستخدمه"),
  },
  buttons: [{ id: "stop", place: "server-menu", label: "Stop Copying", danger: true, visible: () => !!running, onPress: () => void (running && (running.stopped = true)) }, { id: "copy", place: "server-menu", label: "Copy server to",
    rows: ({ server }) => ({ label: "Copy server to", items: [{ id: "new", label: "A new server" }, ...mine().filter((g) => g.id !== server).slice(0, 25).map((g) => ({ id: g.id, label: g.name }))] }),
    onPress: ({ server }, target) => target && clone(server, target) }],
});
