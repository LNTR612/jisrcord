// @version 3.1.0
// @default off
// @permissions gateway rest
// Equicord's ViewIcons: somebody's avatar, banner and decoration, and a server's or group's icon and banner, from the right-click menu.
// Written for Jisr's windows: the original's picture was cut to a circle and taller than Discord's window
const arabic = !!jisr.arabic?.(), say = (ar, en) => (arabic ? ar : en);
const CDN = "https://cdn.discordapp.com";
const asset = (path, hash) => {
  const moves = hash.startsWith("a_");
  return `${CDN}/${path}/${hash}.${moves ? "webp" : jisr.settings.format}?size=${jisr.settings.imgSize}${moves ? "&animated=true" : ""}`;
};
// Jisr cuts a square picture of a person or a server to its usual shape. One pixel off is drawn whole
const SHAPES = { square: [440, 441], wide: [640, 360], banner: [640, 256], small: [288, 289] };
function show(title, url, shape = "square") {
  if (!url) return jisr.toast(say(`${title}: ما فيه`, `${title}: there is none`));
  const [width, height] = SHAPES[shape], big = url.replace(/(?<=[?&]size=)\d+/, "4096");
  jisr.window({
    title, size: "lg", body: { type: "stack", align: "center", children: [{ type: "image", src: url, width, height }] },
    footer: [{ label: say("انسخ الرابط", "Copy Link"), variant: "secondary", action: "copy" }, { label: say("افتح في المتصفح", "Open in Browser"), variant: "primary", action: "open" }],
    onAction: (action) => { if (action === "copy") { jisr.copy(big); jisr.toast(say("انتسخ الرابط", "Copied")); } else if (action === "open") jisr.open(big); },
  });
}
/** What Discord answers, or an error the user can read. */
async function ask(path) {
  const res = await jisr.rest.get(path);
  if (!res.ok) throw Object.assign(new Error(res.status === 404 ? say("ما لقاه ديسكورد", "Discord did not find it") : `HTTP ${res.status}`), { status: res.status });
  return res.json();
}
const told = (fn) => async (target) => {
  try { await fn(target); }
  catch (err) { console.warn(err.message); jisr.toast(`${say("ما ضبطت", "It did not work")}: ${err.message}`); }
};
const serverOf = ({ server, channel }) => server ?? jisr.state.channel(channel ?? jisr.state.active() ?? "")?.guild_id;
/**
 * All that Discord tells about somebody. The menu says who was pressed but not where, so `server` is a guess, and Discord
 * answers 404 when they are not in it. It also has no profile of those you share nothing with, only what everyone may see.
 */
async function profile(user, server) {
  const ways = [...(server ? [`/users/${user}/profile?with_mutual_guilds=false&guild_id=${server}`] : []), `/users/${user}/profile?with_mutual_guilds=false`, `/users/${user}`];
  let first;
  for (const way of ways) {
    try { const out = await ask(way); return out.user ? out : { user: out }; }
    catch (err) {
      first ??= err;
      if (err.status === 429) break; // asking more makes that worse
    }
  }
  throw first;
}
// Somebody without a picture has one of Discord's own
const plain = (user) => `${CDN}/embed/avatars/${Number((BigInt(user) >> 22n) % 6n)}.png`;
const person = {
  avatar: async ({ user }) => {
    // Who Discord tells nothing about still has the plain picture
    const u = jisr.state.user(user) ?? (await profile(user).catch(() => null))?.user;
    show(say("الصورة", "Avatar"), u?.avatar ? asset(`avatars/${user}`, u.avatar) : plain(user));
  },
  server: async ({ user, ...target }) => {
    const server = serverOf(target), hash = server && (await profile(user, server)).guild_member?.avatar;
    show(say("صورته في السيرفر", "Server Avatar"), hash && asset(`guilds/${server}/users/${user}/avatars`, hash));
  },
  banner: async ({ user, ...target }) => {
    const server = serverOf(target), all = await profile(user, server), own = all.guild_member_profile?.banner, hash = own || all.user_profile?.banner || all.user?.banner;
    show(say("البنر", "Banner"), hash && asset(own ? `guilds/${server}/users/${user}/banners` : `banners/${user}`, hash), "banner");
  },
  decoration: async ({ user }) => {
    const name = (await profile(user)).user?.avatar_decoration_data?.asset;
    show(say("زينة الصورة", "Avatar Decoration"), name && `${CDN}/avatar-decoration-presets/${name}.png?size=${jisr.settings.imgSize}&passthrough=true`, "small");
  },
};
/** As Jisr has it, or as Discord answers. One that Jisr knows and Discord does not answer for has none. */
async function ofServer(server, what) {
  const known = jisr.state.guild(server);
  if (known?.[what]) return known[what];
  return (await ask(`/guilds/${server}`).catch((err) => { if (!known) throw err; return known; }))[what];
}
const place = {
  icon: async ({ server }) => { const hash = await ofServer(server, "icon"); show(say("أيقونة السيرفر", "Server Icon"), hash && asset(`icons/${server}`, hash)); },
  banner: async ({ server }) => { const hash = await ofServer(server, "banner"); show(say("بنر السيرفر", "Server Banner"), hash && asset(`banners/${server}`, hash), "wide"); },
};
const typeOf = (channel) => jisr.state.channel(channel)?.type;
/** Who a direct message is with. */
const other = (channel) => { const c = jisr.state.channel(channel); return c?.recipient_ids?.[0] ?? c?.recipients?.[0]?.id; };
const items = (all, to = (target) => target) => all.map(([id, label, fn]) => ({ id: `view-${id}`, label, onPress: told((target) => fn(to(target))) }));
const AVATAR = ["avatar", say("الصورة", "View Avatar"), person.avatar], BANNER = ["banner", say("البنر", "View Banner"), person.banner], DECORATION = ["decoration", say("زينة الصورة", "View Avatar Decoration"), person.decoration];
const label = say("عرض الصور", "View Icons");
jisr.plugin({
  settings: {
    format: { type: "select", title: "Format", description: say("صيغة الصور الثابتة. المتحركة دايم webp", "Choose the image format to use for non-animated images. Animated images will always use .webp"), default: "webp", options: ["webp", "png", "jpg"].map((value) => ({ label: value, value })) },
    imgSize: { type: "select", title: "Image Size", description: say("مقاس الصورة", "The image size to use"), default: "1024", options: ["128", "256", "512", "1024", "2048", "4096"].map((value) => ({ label: value, value })) },
  },
  buttons: [
    { id: "person", place: "user-menu", label, items: items([AVATAR, ["server", say("صورته في السيرفر", "View Server Avatar"), person.server], BANNER, DECORATION]) },
    { id: "server", place: "server-menu", label, items: items([["icon", say("الأيقونة", "View Icon"), place.icon], ["server-banner", say("البنر", "View Banner"), place.banner]]) },
    { id: "dm", place: "channel-menu", label, visible: ({ channel }) => typeOf(channel) === 1 && !!other(channel), items: items([AVATAR, BANNER, DECORATION], ({ channel }) => ({ user: other(channel) })) },
    { id: "group", place: "channel-menu", label: say("عرض الأيقونة", "View Icon"), visible: ({ channel }) => typeOf(channel) === 3, onPress: told(async ({ channel }) => { const hash = (await ask(`/channels/${channel}`)).icon; show(say("أيقونة القروب", "Group DM Icon"), hash && asset(`channel-icons/${channel}`, hash)); }) },
  ],
});
