// What the Equicord modules below share: Discord's events and data, in the shapes Vencord plugins expect.
const camel = (key) => key.replace(/_([a-z])/g, (_, c) => c.toUpperCase());
export const camelKeys = (o) => Object.fromEntries(Object.entries(o ?? {}).map(([k, v]) => [camel(k), v]));

export const user = (u) => u && Object.assign(camelKeys(u), { tag: u.username, getAvatarURL: () => u.avatar ? `https://cdn.discordapp.com/avatars/${u.id}/${u.avatar}.webp` : null });
export const channel = (c) => c && Object.assign(camelKeys(c), {
  guild_id: c.guild_id, parent_id: c.parent_id, recipients: c.recipient_ids ?? (c.recipients ?? []).map((r) => r.id ?? r),
  getGuildId: () => c.guild_id ?? null, isDM: () => c.type === 1, isGroupDM: () => c.type === 3, isPrivate: () => c.type === 1 || c.type === 3,
  isThread: () => [10, 11, 12].includes(c.type), isGuildVoice: () => c.type === 2, isGuildStageVoice: () => c.type === 13, isNSFW: () => !!c.nsfw,
});
export const guild = (g) => g && Object.assign(camelKeys(g), { getIconURL: () => g.icon ? `https://cdn.discordapp.com/icons/${g.id}/${g.icon}.webp` : null });
export const voice = (v) => v && camelKeys(v);

const message = (m) => ({ ...m, author: m.author && { ...m.author, globalName: m.author.global_name } });
const from = (d) => ({ channelId: d.channel_id, guildId: d.guild_id });
// Flux event -> [gateway event, how its payload becomes the Flux one]
export const FLUX = {
  MESSAGE_CREATE: ["MESSAGE_CREATE", (d) => ({ ...from(d), message: message(d), optimistic: false, isPushNotification: false })],
  MESSAGE_UPDATE: ["MESSAGE_UPDATE", (d) => ({ ...from(d), message: message(d) })],
  MESSAGE_DELETE: ["MESSAGE_DELETE", (d) => ({ ...from(d), id: d.id })],
  MESSAGE_DELETE_BULK: ["MESSAGE_DELETE_BULK", (d) => ({ ...from(d), ids: d.ids })],
  MESSAGE_REACTION_ADD: ["MESSAGE_REACTION_ADD", (d) => ({ ...camelKeys(d), optimistic: false })],
  MESSAGE_REACTION_REMOVE: ["MESSAGE_REACTION_REMOVE", (d) => ({ ...camelKeys(d), optimistic: false })],
  TYPING_START: ["TYPING_START", camelKeys],
  RELATIONSHIP_ADD: ["RELATIONSHIP_ADD", (d) => ({ relationship: { ...d, user: user(d.user) } })],
  RELATIONSHIP_REMOVE: ["RELATIONSHIP_REMOVE", (d) => ({ relationship: d })],
  RELATIONSHIP_UPDATE: ["RELATIONSHIP_UPDATE", (d) => ({ relationship: { ...d, user: user(d.user) } })],
  GUILD_CREATE: ["GUILD_CREATE", (d) => ({ guild: { ...d, ...(d.properties ?? {}) } })],
  GUILD_DELETE: ["GUILD_DELETE", (d) => ({ guild: d })],
  CHANNEL_CREATE: ["CHANNEL_CREATE", (d) => ({ channel: channel(d) })],
  CHANNEL_DELETE: ["CHANNEL_DELETE", (d) => ({ channel: channel(d) })],
  CALL_CREATE: ["CALL_CREATE", camelKeys],
  CALL_UPDATE: ["CALL_UPDATE", camelKeys],
  CALL_DELETE: ["CALL_DELETE", camelKeys],
  CONNECTION_OPEN: ["READY_SUPPLEMENTAL", () => ({})],
  VOICE_STATE_UPDATES: ["VOICE_STATE_UPDATE", (d) => ({ voiceStates: [{ ...voice(d), oldChannelId: jisr.state.voice(d.user_id)?.channel_id ?? undefined }] })],
};

const listeners = new Map();
export const wire = (type, fn) => {
  const spec = FLUX[type];
  if (!spec) throw new Error(`Phoenix has no ${type} event for plugins`);
  // Watching only: what a Flux handler returns has no meaning, so nothing here can drop an event
  const watch = (event, take) => jisr.on(event, (d) => void Promise.resolve(fn({ type, ...take(d) })).catch((err) => console.error(err)));
  const stops = [watch(...spec)];
  if (type === "VOICE_STATE_UPDATES") stops.push(jisr.on("VOICE_STATE_UPDATE_BATCH", (d) => void (d.voice_states ?? []).forEach((s) => fn({ type, ...spec[1]({ guild_id: d.guild_id, ...s }) }))));
  return () => stops.forEach((stop) => stop());
};
export const FluxDispatcher = {
  subscribe(type, fn) {
    listeners.set(fn, [...(listeners.get(fn) ?? []), [type, wire(type, fn)]]);
  },
  unsubscribe(type, fn) {
    for (const [t, stop] of listeners.get(fn) ?? []) if (t === type) stop();
    listeners.set(fn, (listeners.get(fn) ?? []).filter(([t]) => t !== type));
  },
};

export const preSend = new Set();
export const preEdit = new Set();
export const settingsOf = { current: null };

const KINDS = { 0: "text", 1: "number", 2: "number", 3: "switch", 4: "select", 5: "slider" };
const convert = (def) => {
  const out = {};
  for (const [key, o] of Object.entries(def ?? {})) {
    const type = KINDS[o.type];
    if (!type || o.hidden) continue;
    const options = o.options?.map(({ label, value }) => ({ label, value }));
    out[key] = { type, title: o.displayName ?? key, description: o.description ?? "", options, default: type === "select" ? o.options.find((x) => x.default)?.value ?? o.options[0]?.value : o.default ?? (type === "text" ? "" : undefined), onChange: o.onChange };
    if (type === "slider" && o.markers?.length) Object.assign(out[key], { min: o.markers[0], max: o.markers.at(-1), step: o.stickToMarkers === false ? undefined : o.markers[1] - o.markers[0] });
  }
  return out;
};

const option = (o, words, last) => {
  const text = last ? words.splice(0).join(" ") : words.shift();
  if (text === undefined || text === "") return undefined;
  const value = [4, 10].includes(o.type) ? Number(text) : o.type === 5 ? /^(true|yes|on|1)$/i.test(text) : [6, 7, 8, 9].includes(o.type) ? text.replace(/\D/g, "") : o.choices?.find((c) => c.name === text || c.label === text)?.value ?? text;
  return { name: o.name, type: o.type, value: String(value) === "NaN" ? text : typeof value === "boolean" ? value : String(value) };
};
const command = (c) => ({
  name: c.name,
  description: [c.description, ...(c.options ?? []).map((o) => (o.required ? `<${o.name}>` : `[${o.name}]`))].join(" "),
  async run(text, { channel: id }) {
    const words = text.split(/ +/).filter(Boolean);
    let options = c.options ?? [], path = null;
    if (options.some((o) => o.type === 1)) {
      const sub = options.find((o) => o.name === words[0]);
      if (!sub) return `Pick one: ${options.map((o) => o.name).join(", ")}`;
      words.shift();
      path = sub.name;
      options = sub.options ?? [];
    }
    const missing = options.filter((o) => o.required).slice(words.length)[0];
    if (missing) return `Missing: ${missing.name}. ${missing.description ?? ""}`;
    const args = options.map((o, i) => option(o, words, i === options.length - 1)).filter(Boolean);
    const ch = channel(jisr.state.channel(id)) ?? { id };
    const out = await c.execute(path ? [{ name: path, type: 1, options: args }] : args, { channel: ch, guild: guild(jisr.state.guild(ch.guild_id)) });
    if (out?.content) await send(id, out.content);
  },
});
export async function send(channelId, content, extra = {}) {
  const nonce = String((BigInt(Date.now()) - 1420070400000n) << 22n);
  const res = await jisr.rest.post(`/channels/${channelId}/messages`, { content, nonce, tts: false, flags: 0, ...extra });
  if (!res.ok) throw new Error(`Discord answered ${res.status}`);
  return { body: res.json() };
}

export function run(plugin, messages) {
  const has = (fn) => typeof fn === "function";
  if (has(plugin.onBeforeMessageSend)) preSend.add(plugin.onBeforeMessageSend.bind(plugin));
  if (has(plugin.onBeforeMessageEdit)) preEdit.add((channelId, _id, msg) => plugin.onBeforeMessageEdit(channelId, _id, msg));
  for (const [type, fn] of Object.entries(plugin.flux ?? {})) wire(type, fn.bind(plugin));
  const each = (set, call) => {
    for (const fn of set) {
      const out = call(fn);
      if (out?.cancel) return false;
    }
  };
  const ready = (m) => {
    m.invalidEmojis ??= [];
    m.validNonShortcutEmojis ??= [];
    return m;
  };
  const clean = (m) => (delete m.invalidEmojis, delete m.validNonShortcutEmojis, m);
  jisr.plugin({
    settings: convert(plugin.settings?.def ?? settingsOf.current?.def ?? plugin.options),
    commands: (plugin.commands ?? []).map(command),
    ...(messages && {
      beforeMessage: (m) => (each(preSend, (fn) => fn(m.channel_id, ready(m), { stickers: m.sticker_ids ?? [], uploads: [] }, { replyOptions: {} })) === false ? false : void clean(m)),
      beforeEdit: (m) => (each(preEdit, (fn) => fn(m.channel_id, "", ready(m))) === false ? false : void clean(m)),
    }),
    start: () => plugin.start?.call(plugin),
    stop: () => plugin.stop?.call(plugin),
  });
}
