// What the modules beside it, and the plugins that come with Jisr, are made of, on top of `jisr.*`.
// What Jisr has no match for throws, so a plugin that needs it fails its test instead of half working.
(() => {
  const jisr = globalThis.jisr;
  const guard = (fn, ...args) => {
    try {
      const out = fn?.(...args);
      out?.catch?.((err) => console.error(err));
      return out;
    } catch (err) {
      console.error(err);
    }
  };
  const copy = (v) => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));
  const cleanups = [];
  const cleanup = (fn) => (cleanups.push(fn), fn);
  const missing = (what) => () => { throw new Error(`${what} has no match in Jisr`); };

  // ---- what QuickJS lacks ----
  const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  const toBase64 = (bytes) => {
    let out = "";
    for (let i = 0; i < bytes.length; i += 3) {
      const n = (bytes[i] << 16) | ((bytes[i + 1] ?? 0) << 8) | (bytes[i + 2] ?? 0);
      out += B64[n >> 18] + B64[(n >> 12) & 63] + (i + 1 < bytes.length ? B64[(n >> 6) & 63] : "=") + (i + 2 < bytes.length ? B64[n & 63] : "=");
    }
    return out;
  };
  const fromBase64 = (text) => {
    text = text.replace(/[\s=]+/g, "");
    const out = new Uint8Array((text.length * 3) >> 2);
    for (let i = 0, n = 0, bits = 0, at = 0; i < text.length; i++) {
      const v = B64.indexOf(text[i]);
      if (v < 0) throw new Error("not base64");
      n = ((n << 6) | v) & 0xffffff;
      if ((bits += 6) >= 8) out[at++] = (n >> (bits -= 8)) & 255;
    }
    return out;
  };
  globalThis.TextEncoder ??= class { encode(s = "") { return Uint8Array.from(unescape(encodeURIComponent(s)), (c) => c.charCodeAt(0)); } };
  globalThis.TextDecoder ??= class { decode(b = []) { const v = new Uint8Array(b.buffer ?? b, b.byteOffset ?? 0, b.byteLength); let s = ""; for (let i = 0; i < v.length; i += 4096) s += String.fromCharCode(...v.subarray(i, i + 4096)); try { return decodeURIComponent(escape(s)); } catch { return s; } } };
  globalThis.btoa ??= (s) => toBase64(Uint8Array.from(String(s), (c) => c.charCodeAt(0)));
  globalThis.atob ??= (s) => { let out = ""; for (const b of fromBase64(String(s))) out += String.fromCharCode(b); return out; };
  globalThis.structuredClone ??= copy;
  URL.parse ??= (u, base) => { try { return new URL(u, base); } catch { return null; } };
  URL.canParse ??= (u, base) => !!URL.parse(u, base);

  const plainFetch = jisr.fetch;
  globalThis.fetch = async (url, init = {}) => {
    const r = await plainFetch(String(url), { method: init.method, headers: init.headers, body: init.body == null ? null : String(init.body), base64: true });
    const bytes = fromBase64(r.base64);
    const headers = r.headers;
    return {
      url: String(url), redirected: false, status: r.status, ok: r.ok,
      headers: { get: (n) => headers[n.toLowerCase()] ?? null, has: (n) => n.toLowerCase() in headers },
      text: async () => new TextDecoder().decode(bytes), json: async () => JSON.parse(new TextDecoder().decode(bytes)),
      bytes: async () => bytes, arrayBuffer: async () => bytes.buffer,
    };
  };

  // ---- settings ----
  const OptionType = Object.freeze({ STRING: "string", NUMBER: "number", BIGINT: "bigint", BOOLEAN: "boolean", SELECT: "select", SLIDER: "slider", CUSTOM: "custom", COMPONENT: "component" });
  let options = {};
  const fallback = (o) => (o?.default !== undefined ? o.default : o?.options?.find((x) => x.default)?.value ?? (o?.type === "select" ? o.options[0]?.value : undefined));
  const listeners = [];
  const changed = (key, value) => {
    for (const l of listeners) if (l.path === key || l.path === undefined) guard(l.fn, value, key);
  };
  const write = (key, value) => {
    jisr.settings[key] = typeof value === "bigint" ? String(value) : value;
    guard(options[key]?.onChange, value);
    changed(key, value);
  };
  // A list or object kept in a setting is saved again whenever something inside it changes
  const watched = (value, save) =>
    value && typeof value === "object"
      ? new Proxy(value, {
          get: (o, k) => (typeof k === "symbol" || typeof o[k] === "function" ? o[k] : watched(o[k], save)),
          set: (o, k, v) => ((o[k] = v), save(), true),
          deleteProperty: (o, k) => (delete o[k], save(), true),
        })
      : value;
  const kept = new Map();
  const readSetting = (key) => {
    const option = options[key];
    if (kept.has(key)) return kept.get(key).proxy;
    let value = jisr.settings[key];
    if (value === undefined || value === null) value = copy(typeof fallback(option) === "bigint" ? String(fallback(option)) : fallback(option));
    if (option?.type === "bigint" && value != null) return BigInt(value);
    if (option?.type === "select") {
      // Jisr's settings page hands every choice back as text
      const match = option.options.find((o) => String(o.value) === String(value));
      return match ? match.value : value;
    }
    if (value && typeof value === "object") {
      const proxy = watched(value, () => jisr.settings[key] = value);
      kept.set(key, { proxy });
      return proxy;
    }
    return value;
  };
  const store = new Proxy({}, {
    get: (_, key) => (typeof key === "string" ? readSetting(key) : undefined),
    set: (_, key, value) => {
      kept.delete(key);
      const plain = copy(typeof value === "bigint" ? String(value) : value);
      write(key, plain);
      // `const all = store.all ??= {}` goes on to change the object itself
      if (value && typeof value === "object") setTimeout(() => { if (JSON.stringify(value) !== JSON.stringify(plain)) (kept.delete(key), write(key, copy(value))); }, 0);
      return true;
    },
    deleteProperty: (_, key) => (kept.delete(key), (jisr.settings[key] = null), true),
    has: (_, key) => key in options,
    ownKeys: () => Object.keys(options),
    getOwnPropertyDescriptor: () => ({ enumerable: true, configurable: true }),
  });
  const words = (key) => key.replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/^./, (c) => c.toUpperCase());
  /** The ones Jisr's settings page can draw. */
  const drawn = () => {
    const out = {};
    for (const [key, o] of Object.entries(options)) {
      const hidden = typeof o.hidden === "function" ? guard(() => o.hidden.call({ store })) : o.hidden;
      if (hidden || o.disabled === true) continue;
      if (o.type === "component") {
        if (typeof o.render === "function") out[key] = { type: "open", title: o.displayName ?? words(key), description: o.description ?? "", onChange: () => part(key, o) };
        continue;
      }
      const base = { name: o.displayName ?? words(key), description: o.description ?? "", default: typeof fallback(o) === "bigint" ? String(fallback(o)) : fallback(o), onChange: (v) => { kept.delete(key); const now = readSetting(key); guard(o.onChange, now ?? v); changed(key, now); } };
      if (o.type === "boolean") out[key] = { ...base, type: "boolean", default: !!base.default };
      else if (o.type === "string" || o.type === "bigint") out[key] = { ...base, type: "string", default: base.default ?? "" };
      else if (o.type === "number") out[key] = { ...base, type: "number", min: o.min, max: o.max };
      else if (o.type === "slider") out[key] = { ...base, type: "slider", min: Math.min(...o.markers), max: Math.max(...o.markers), step: o.stickToMarkers === false ? 0.1 : undefined };
      else if (o.type === "select") out[key] = { ...base, type: "select", default: String(base.default), options: o.options.map((x) => ({ label: x.label, value: String(x.value) })) };
    }
    return out;
  };
  /** A part of the settings the plugin draws itself, in a window of its own. */
  const part = (key, o) => {
    const at = { store, def: options };
    const body = () => dress(guard(() => o.render.call(at)) ?? { type: "text", text: "…" });
    const shown = jisr.window({ title: o.displayName ?? words(key), body: body(), onAction: (action, value) => { const done = guard(() => o.onAction?.call(at, action, value)); shown.update({ body: body() }); done?.then?.(() => shown.update({ body: body() })); } });
  };
  let name = "";
  const settingsObject = (def) => { const s = { def, store, plain: store, get pluginName() { return name; }, withPrivateSettings: () => s, use: () => store }; return s; };
  // Everybody's settings: a plugin finds its own there, and that the others are off
  const allSettings = {
    plugins: new Proxy({}, { get: (_, n) => (n === name ? store : { enabled: false }), has: (_, n) => n === name }),
    uiElements: { chatBarButtons: {}, messagePopoverButtons: {} }, enabledThemes: [], enabledThemeLinks: [], themeLinks: [], themeNames: {},
  };
  const SettingsStore = {
    store: allSettings, plain: allSettings,
    addChangeListener: (path, fn) => void listeners.push({ path: path.split(".").pop(), fn }),
    addPrefixChangeListener: (_, fn) => void listeners.push({ fn }),
    addGlobalChangeListener: (fn) => void listeners.push({ fn }),
    removeChangeListener: (_, fn) => SettingsStore.removeGlobalChangeListener(fn),
    removePrefixChangeListener: (_, fn) => SettingsStore.removeGlobalChangeListener(fn),
    removeGlobalChangeListener: (fn) => { const at = listeners.findIndex((l) => l.fn === fn); if (at >= 0) listeners.splice(at, 1); },
    markAsChanged() {},
  };

  // ---- what is known about the account ----
  const some = (v) => v ?? undefined;
  const presences = new Map();
  let ownStatus = { status: "online", activities: [] };
  // Asked for again and again while a plugin looks through everything. Kept until it is done, so it is never old
  let moment;
  const during = (key, make) => {
    if (!moment) (moment = new Map(), Promise.resolve().then(() => (moment = undefined)));
    if (!moment.has(key)) moment.set(key, make());
    return moment.get(key);
  };
  const inVoice = (id) => during("voice", () => { const all = new Map(); for (const v of jisr.state.voiceIn("") ?? []) (all.get(v.channel_id) ?? all.set(v.channel_id, []).get(v.channel_id)).push(v); return all; }).get(id) ?? [];
  const guild = (id) => {
    const g = id && jisr.state.guild(String(id));
    if (!g) return undefined;
    // Lists are asked for only when a plugin reads them
    let roles;
    const held = () => (roles ??= during(`roles ${g.id}`, () => jisr.state.roles(g.id) ?? { all: [], mine: [] }));
    return Object.defineProperties(g, {
      roles: { get: () => held().all, enumerable: false },
      members: { get: () => [{ user: jisr.state.me(), user_id: jisr.state.me()?.id, roles: held().mine }], enumerable: false },
      channels: { get: () => jisr.state.channels(g.id), enumerable: false },
      voice_states: { get: () => jisr.state.voiceInGuild(g.id) ?? [], enumerable: false },
    });
  };
  const channel = (id) => {
    const c = id && jisr.state.channel(String(id));
    if (c) c.permission_overwrites ??= [];
    return some(c);
  };
  const related = (kind) => Object.entries(jisr.state.relationships() ?? {}).filter(([, t]) => t === kind).map(([id, type]) => ({ id, type, since: jisr.state.friendSince(id) ?? undefined, user: jisr.state.user(id) ?? { id } }));
  // Jisr knows friends' from before the plugin was on
  const presence = (id) => (id === jisr.state.me()?.id ? ownStatus : presences.get(id) ?? some(jisr.state.presence(String(id))));
  // Asked for only when a profile is opened, by a plugin that reads them
  const profiles = new Map();
  let readsProfiles = false;
  const loadProfile = async (id) => {
    const had = profiles.get(id);
    if (!readsProfiles || (had && Date.now() - had.at < 3e5)) return;
    const answer = await RestAPI.get(`/users/${id}/profile?with_mutual_guilds=true&with_mutual_friends_count=true`).catch(() => null);
    if (profiles.size > 50) profiles.clear();
    profiles.set(id, { at: Date.now(), profile: answer?.body ?? undefined });
  };
  const stores = {
    me: () => some(during("me", () => jisr.state.me())),
    status: () => ownStatus,
    user: (id) => some(jisr.state.user(String(id))),
    guild,
    guilds: () => (jisr.state.guilds() ?? []).map((g) => guild(g.id)),
    channel,
    channels: (g) => jisr.state.channels(g ?? ""),
    activeChannelId: () => jisr.state.active() ?? null,
    windowFocused: () => true,
    relationship: (id) => { const type = jisr.state.relationship(String(id)); return type ? { id, type, since: jisr.state.friendSince(String(id)) ?? undefined, user: jisr.state.user(String(id)) } : undefined; },
    friends: () => related(1),
    blocked: () => related(2),
    voiceState: (id) => some(jisr.state.voice(String(id))),
    voiceChannelUsers: (id) => [...inVoice(String(id))],
    presence,
    messages: (id, limit = 100) => (jisr.state.messages(String(id)) ?? []).slice(-limit),
    message: (_, id) => some(jisr.state.message(String(id))),
    profile: (id) => profiles.get(String(id))?.profile,
    frecency: () => undefined,
    loadFrecency: async () => missing("the list of favourite GIFs")(),
    unreadChannels: () => [],
    cachedDmSummaries: () => [],
  };

  // ---- gateway ----
  const OPS = { HEARTBEAT: 1, IDENTIFY: 2, PRESENCE_UPDATE: 3, VOICE_STATE_UPDATE: 4, RESUME: 6, REQUEST_GUILD_MEMBERS: 8, CALL_CONNECT: 13, GUILD_SUBSCRIPTIONS: 14, STREAM_CREATE: 18, STREAM_DELETE: 19, STREAM_SET_PAUSED: 22, GUILD_SUBSCRIPTIONS_BULK: 37 };
  const op = (v) => (typeof v === "number" || /^\d+$/.test(v) ? Number(v) : OPS[v]);
  const opName = (n) => Object.keys(OPS).find((k) => OPS[k] === n) ?? String(n);
  // What Jisr and its pages tell plugins of, besides Discord's own events
  const HEARD = ["jisr:channel-select", "jisr:messages-loaded", "jisr:keydown", "jisr:keyup", "jisr:modifiers", "jisr:extension-click", "jisr:local-message-delete"];
  const clicks = new Set();
  const clicked = (slot, id, action, more = {}) => {
    const event = { slot, owner: name, id, target: "", action, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, channelId: jisr.state.active() ?? undefined, ...more };
    for (const fn of [...clicks]) guard(fn, event, "jisr:extension-click");
    return event;
  };
  // One after another in the order they came, and once `state` has taken them in
  const heard = [];
  let waits = false;
  const flush = () => {
    waits = false;
    while (heard.length && heard[0].due <= Date.now()) { const { fn, args } = heard.shift(); guard(fn, ...args); }
    if (heard.length && !waits) (waits = true, setTimeout(flush, Math.max(1, heard[0].due - Date.now())));
  };
  const hearIn = (ms, fn, ...args) => { heard.push({ due: Date.now() + ms, fn, args }); if (!waits) (waits = true, setTimeout(flush, ms)); };
  const afterwards = (fn, ...args) => hearIn(10, fn, ...args);
  const ours = (event) => event.replace(/^[a-z]+:/, "jisr:");
  const before = (event, fn) => cleanup(jisr.on(ours(event), (d) => fn(d, event)));
  const on = (event, fn) => {
    event = ours(event);
    if (event === "*") return missing("listening to every event")();
    // What Jisr hears itself, under the names used here
    if (event === "jisr:speaking") return cleanup(jisr.on("VOICE_SPEAKING", (d) => void afterwards(fn, { userId: d.user_id, speakingFlags: d.speaking }, event)));
    if (event.startsWith("jisr:") && !HEARD.includes(event)) return missing(event)();
    if (event === "jisr:extension-click") { clicks.add(fn); return cleanup(() => clicks.delete(fn)); }
    // Jisr leaves the megabytes of lists out of what plugins hear of READY. They are put back one by one, when read
    if (event === "READY") return cleanup(jisr.on(event, (d) => {
      const own = copy(d), lists = { guilds: () => stores.guilds(), private_channels: () => (jisr.state.dms() ?? []).map((c) => ({ ...c, recipients: (c.recipient_ids ?? []).map((id) => jisr.state.user(id) ?? { id }) })), users: () => related(1).map((r) => r.user), merged_members: () => [], user_guild_settings: () => jisr.state.guildSettings() ?? { entries: [] } };
      for (const [key, make] of Object.entries(lists)) { let made; if (!own[key]) Object.defineProperty(own, key, { get: () => (made ??= make()), enumerable: true }); }
      hearIn(60, fn, own, event);
    }));
    // After Discord had it, and without a way to change it
    return cleanup(jisr.on(event, (d) => { afterwards(fn, event === "READY_SUPPLEMENTAL" ? d : copy(d), event); }));
  };
  const beforeSend = (which, fn) => {
    const n = op(which);
    if (n === undefined) return missing(`the command ${which}`)();
    return cleanup(jisr.onSend(n, (d) => {
      const frame = { op: n, name: opName(n), d };
      const out = fn(d, frame);
      return out === undefined ? (frame.d === d ? undefined : frame.d) : out;
    }));
  };
  const gateway = {
    on, before, beforeSend,
    onSend: (which, fn) => beforeSend(which, (d, f) => { const own = copy(f); setTimeout(() => guard(fn, own.d, own), 0); }),
    send: (n, d) => jisr.send(n, d ?? null),
    dispatch: (event, d) => jisr.emit(event, d),
  };

  // ---- Discord's API ----
  const call = (method) => async (o) => {
    const { url, query, body } = typeof o === "string" ? { url: o } : o;
    const asked = Object.entries(query ?? {}).filter(([, v]) => v != null).map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(v)}`).join("&");
    // Jisr sends no plugin's request there, and knows the answer
    if (method === "get" && url === "/users/@me" && jisr.state.me()) return { status: 200, ok: true, headers: {}, body: jisr.state.me(), text: "" };
    const path = url + (asked && (url.includes("?") ? "&" : "?") + asked);
    const r = method === "get" || method === "delete" ? await jisr.rest[method](path) : await jisr.rest[method](path, body ?? null);
    let parsed = null;
    try { parsed = r.text ? JSON.parse(r.text) : null; } catch {}
    const answer = { status: r.status, ok: r.ok, headers: r.headers, body: parsed, text: r.text };
    if (!r.ok) throw Object.assign(new Error(parsed?.message ?? `HTTP ${r.status}`), answer);
    return answer;
  };
  const restHooks = [];
  const RestAPI = { get: call("get"), post: call("post"), put: call("put"), patch: call("patch"), del: call("delete"), onBeforeRequest: (fn) => (restHooks.push(fn), cleanup(() => { const at = restHooks.indexOf(fn); if (at >= 0) restHooks.splice(at, 1); })) };

  // ---- text drawn from their little interface trees ----
  const flat = (node) => {
    if (node == null || node === false || node === true) return "";
    if (Array.isArray(node)) return node.map(flat).filter(Boolean).join("\n");
    if (typeof node !== "object") return String(node);
    if (node.type === "row") return (node.children ?? []).map(flat).filter(Boolean).join("  ");
    if (node.children) return node.children.map(flat).filter(Boolean).join("\n");
    if (node.type === "heading") return [node.title, node.description].filter(Boolean).join("\n");
    if (node.type === "image") return node.src ?? "";
    if (node.type === "user_mention") return node.name ?? jisr.state.user(node.userId)?.username ?? node.userId;
    return node.text ?? node.label ?? node.tooltip ?? "";
  };
  const INTERACTIVE = ["input", "select", "switch", "checkbox", "slider", "color", "tabs", "button", "profile_collection"];
  const all = (node, found = []) => { if (Array.isArray(node)) node.forEach((n) => all(n, found)); else if (node && typeof node === "object") { found.push(node); all(node.children, found); } return found; };
  const asks = (node) => all(node).some((n) => INTERACTIVE.includes(n.type) || (n.type === "row" && n.action));
  const picture = (u) => (u?.avatar ? `https://cdn.discordapp.com/avatars/${u.id}/${u.avatar}.png?size=64` : `https://cdn.discordapp.com/embed/avatars/${u?.id ? Number((BigInt(u.id) >> 22n) % 6n) : 0}.png`);
  /** The tree with names and pictures of the people it shows put in, which the pages can't look up. */
  const dress = (node) => {
    if (node?.type === "plugin_settings") return { type: "stack", gap: 14, children: Object.entries(drawn()).map(([key, o]) => {
      const now = readSetting(key), about = { type: "text", text: [o.title ?? o.name, o.description].filter(Boolean).join("\n"), size: 13 }, action = `\u0002${key}`;
      if (o.type === "boolean") return { type: "switch", id: key, label: o.name, description: o.description, value: !!now, action };
      if (o.type === "select") return { type: "stack", gap: 4, children: [about, { type: "select", id: key, value: String(now), options: o.options, action }] };
      return o.type === "open" ? null : { type: "stack", gap: 4, children: [about, { type: "input", id: key, value: String(now ?? ""), action }] };
    }).filter(Boolean) };
    if (Array.isArray(node)) return node.map(dress).filter((n) => n != null && n !== false && n !== true);
    if (!node || typeof node !== "object") return node;
    const out = { ...node };
    if (out.children) out.children = dress([].concat(out.children));
    if (out.icon) out.icon = drawnIcon(out.icon);
    if (out.type === "user_mention" && out.name == null) { const u = jisr.state.user(out.userId); if (u) out.name = u.global_name || u.username; }
    if (out.type === "avatar" && !out.src) out.src = picture(jisr.state.user(out.userId) ?? { id: out.userId });
    return out;
  };
  const modals = {
    alert: (title, body) => { const o = typeof title === "object" ? title : { title, body }; jisr.window({ title: o.title ?? name, size: "sm", body: { type: "text", text: String(o.body ?? o.message ?? "") } }); return true; },
    confirm(o) {
      const { title = name, body, message, confirmText = "Confirm", onConfirm } = typeof o === "string" ? { title: o } : o;
      const w = jisr.window({
        title, size: "sm", body: { type: "text", text: String(body ?? message ?? "") },
        footer: [{ label: "Cancel", variant: "secondary", action: "cancel" }, { label: confirmText, variant: o.danger ? "danger" : "primary", action: "confirm" }],
        onAction: (action) => { w.close(); if (action === "confirm") guard(onConfirm, { id: w.id, owner: name }); },
      });
      return { id: w.id, native: true };
    },
    open(o) {
      if (typeof o === "string" || !o?.body || typeof o.body === "string") return o.onConfirm ? modals.confirm(o) : modals.alert(o);
      const look = (o) => ({ ...(o.title !== undefined && { title: o.title || name }), ...(o.size && { size: o.size }), ...(o.body !== undefined && { body: dress(o.body) }), ...(o.footer !== undefined && { footer: o.footer }) });
      const own = (action, value) => { const key = action.slice(1), spec = drawn()[key]; store[key] = spec.type === "boolean" ? value === "true" : spec.type === "number" || spec.type === "slider" ? Number(value) || 0 : value; w.update({ body: dress(o.body) }); };
      const w = jisr.window({ title: name, ...look(o), onAction: (action, value) => (action.startsWith("\u0002") ? own(action, value) : o.onAction?.(action, value)), onClose: () => o.onClose?.() });
      return { id: w.id, native: true, update: (next) => w.update(look(next)), close: w.close };
    },
  };

  // ---- what is drawn at messages, names and members ----
  const COLOURS = { success: "positive", default: "" };
  const tone = (c) => COLOURS[c] ?? c ?? "";
  /** One line of pieces: words and icons one after another. */
  const line = (node) => {
    if (node == null || typeof node === "boolean") return [];
    if (Array.isArray(node)) return node.flatMap(line);
    if (typeof node !== "object") return [{ text: String(node), color: "muted" }];
    if (node.type === "badge") return [{ text: String(node.text ?? ""), color: tone(node.bg ?? node.color) || "brand" }];
    if (node.type === "icon" && node.icon) return [{ icon: drawnIcon(node.icon), color: tone(node.color) || "muted" }];
    if (node.type === "dot") return [{ text: "●", color: tone(node.color) || "muted" }];
    if (node.type === "button") return [{ ...(node.icon && !node.label ? { icon: drawnIcon(node.icon) } : { text: node.label ?? node.tooltip ?? "" }), color: tone(node.color) || "link" }];
    if (node.type === "image" || node.type === "avatar" || node.type === "divider") return [];
    if (node.children) return node.children.flatMap(line);
    const text = flat(node);
    return text ? [{ text, color: tone(node.color) || (node.type === "text" || node.type === "markdown" ? "" : "muted"), ...(node.type === "markdown" && { markup: true }) }] : [];
  };
  /** Under a message each thing below another is a line of its own. */
  const lines = (node) => {
    if (node == null || typeof node === "boolean") return [];
    if (Array.isArray(node)) return node.flatMap(lines);
    if (typeof node === "object" && ["stack", "card", "scroll"].includes(node.type)) return (node.children ?? []).flatMap(lines);
    const parts = line(node), words = parts.filter((p) => p.text);
    if (words.length < 2) return parts;
    return [{ text: words.map((p) => p.text).join("  "), color: words.find((p) => p.color)?.color ?? "", markup: words.some((p) => p.markup) }];
  };
  const drawing = (kind, make) => {
    const held = new Map(); // id of the one who draws -> { render, late }
    let stop;
    return {
      held,
      add(id, render, more = {}) {
        held.set(id, { render, late: new Map(), ...more });
        stop ??= jisr.draw(kind, (target) => [...held].flatMap(([id, one]) => {
          // What has to wait shows as it was, and is drawn again once it came out different
          const show = (node) => {
            const now = JSON.stringify(node ?? null);
            if (now === (one.late.get(target)?.now ?? "null")) return;
            if (one.late.size > 300) one.late.delete(one.late.keys().next().value);
            one.late.set(target, { now, node });
            jisr.refresh(kind, target);
          };
          let node = make(one.render, target, show, one);
          if (typeof node?.then === "function") { node.then(show, (err) => console.error(err)); node = null; }
          node ??= one.late.get(target)?.node;
          return (kind === "message" ? lines : line)(node);
        }));
        jisr.refresh(kind);
        return cleanup(() => (held.delete(id), void jisr.refresh(kind)));
      },
      remove: (id) => { const had = held.delete(id); if (had) jisr.refresh(kind); return had; },
      refresh: (id) => jisr.refresh(kind, id),
    };
  };
  const looks = (m) => {
    const guildId = channel(m.channel_id)?.guild_id, mine = m.member?.roles ?? [];
    const roles = mine.length && guildId ? (jisr.state.roles(guildId)?.all ?? []).filter((r) => mine.includes(r.id) && r.color).sort((a, b) => b.position - a.position) : [];
    return { nick: m.member?.nick ?? m.author?.global_name ?? m.author?.username ?? "", iconRoleId: "", guildMemberAvatar: m.member?.avatar ?? "", colorRoleName: roles[0]?.name ?? "", colorString: roles[0] ? `#${roles[0].color.toString(16).padStart(6, "0")}` : "" };
  };
  const accessoryOf = (render, id, show) => { const message = jisr.state.message(id); return message && guard(render, { channelId: message.channel_id, messageId: id, message, channel: channel(message.channel_id) }, show); };
  const under = drawing("message", accessoryOf);
  const beside = drawing("name", (render, id) => { const message = jisr.state.message(id); return message && guard(render, { author: looks(message), channel: channel(message.channel_id), compact: false, decorations: [null, []], message }); });
  const memberLines = drawing("member", (render, id, _, { onlyIn }) => {
    const guildId = channel(jisr.state.active())?.guild_id;
    if (onlyIn === (guildId ? "dms" : "guilds")) return null;
    const user = jisr.state.user(id) ?? { id }, dm = !guildId && (jisr.state.dms() ?? []).find((c) => c.type === 1 && c.recipient_ids?.[0] === id);
    const out = guard(render, guildId ? { type: "guild", user, guildId, isOwner: jisr.state.guild(guildId)?.owner_id === id } : { type: "dm", user, ...(dm && { channel: dm }) });
    return [].concat(out ?? []).filter(Boolean).map((d) => (d.type ? d : { type: "row", children: [d.icon && { type: "icon", icon: d.icon, color: d.color ?? "muted" }, d.text && { type: "text", text: d.text, color: d.background ?? d.color ?? "muted" }].filter(Boolean) }));
  });
  /** `add` and the rest for things that stay the same: at one message, at one user's messages, or at all. */
  const fixedAt = (kind, drawer, whose) => {
    const held = new Map(); // id -> { meta, target }
    const node = ({ meta: m }) => m.node ?? { type: "row", children: [m.icon && { type: "icon", icon: m.icon, color: m.color }, (m.text ?? m.label) && (!m.iconOnly || String(m.text ?? m.label).length < 15) && { type: "text", text: m.text ?? m.label, color: m.color }].filter(Boolean) };
    const it = {
      held, node,
      add(id, meta = {}, target = "") {
        if (!held.size) drawer.add(`fixed-${kind}`, (props) => [...held.values()].filter((h) => !h.target || whose(props).includes(h.target)).map(node));
        held.set(id, { meta: { ...meta }, target });
        drawer.refresh();
        return cleanup(() => it.remove(id));
      },
      update: (id, change) => { const h = held.get(id); if (!h) return false; Object.assign(h.meta, change); drawer.refresh(); return true; },
      remove: (id) => { const had = held.delete(id); if (had) drawer.refresh(); if (!held.size) drawer.remove(`fixed-${kind}`); return had; },
      list: () => [...held].map(([id, h]) => ({ slot: kind, id, owner: name, target: h.target, meta: h.meta })), openMenu: () => false,
    };
    return it;
  };
  const underFixed = fixedAt("message_accessory", under, (p) => [p.messageId]), besideFixed = fixedAt("message_decoration", beside, (p) => [p.message.id, p.message.author?.id]);
  /** The buttons in what is under a message can't be pressed there, so they are in its right-click menu. */
  const pressable = (id) => [...[...underFixed.held].filter(([, h]) => h.target === id && (h.meta.onClick || h.meta.onAction)).flatMap(([slot, h]) => {
    const run = (action) => () => (h.meta.onAction ?? h.meta.onClick)(clicked("message_accessory", slot, action, { messageId: id, target: id }));
    const buttons = all(h.meta.node).filter((n) => n.action);
    return buttons.length ? buttons.map((n) => ({ id: `${slot}:${n.action}`, label: n.label || n.tooltip || n.action, onClick: run(n.action) })) : [{ id: slot, label: h.meta.label ?? h.meta.tooltip ?? name, onClick: run() }];
  }), ...[...under.held].flatMap(([slot, one]) => {
    if (slot.startsWith("fixed-")) return [];
    const node = accessoryOf(one.render, id, () => {});
    if (!node || typeof node.then === "function") return [];
    return all(node).filter((n) => n.action && (n.type === "button" || n.type === "row")).map((n) => ({ id: `${slot}:${n.action}`, label: n.label || n.tooltip || flat(n).split("\n")[0].slice(0, 60) || n.action, onClick: (e) => one.onAction ? one.onAction({ ...e, slot: "message_accessory", id: slot, action: n.action }) : clicked("message_accessory", slot, n.action, { messageId: id, target: id }) }));
  })];

  // ---- profiles ----
  const profileParts = new Map(), fixedParts = new Map();
  const onProfile = (kind) => (id, render, priority = 0) => {
    if (typeof render !== "function") {
      // A part that is the same on every profile, or on the one of `target`
      const meta = render ?? {}, target = priority || "";
      fixedParts.set(id, meta);
      render = (props) => (target && target !== props.userId ? null : meta.render?.(props) ?? meta.node ?? (meta.label || meta.text ? { type: "button", id, label: meta.label ?? meta.text, icon: meta.icon, action: id } : null));
    }
    const slot = kind === "collection" ? "profile_collection" : "profile_section", key = `${kind}:${id}`;
    const node = async (user) => { await loadProfile(user); const out = await render(kind === "collection" ? { user: jisr.state.user(user) ?? { id: user }, isSideBar: false } : { userId: user, isSideBar: false }); return out == null || typeof out === "boolean" ? null : out; };
    profileParts.get(key)?.remove();
    const button = jisr.button({
      id: key, place: "profile", label: name,
      async show({ user }) {
        const out = await node(user);
        if (!out) return null;
        const c = all(out).find((n) => n.type === "profile_collection");
        if (c) return { label: c.count ? `${c.label} (${c.count})` : c.label, images: (c.previews ?? []).map((p) => p.src ?? (p.userId && picture(jisr.state.user(p.userId) ?? { id: p.userId }))).filter(Boolean), more: Math.max(0, (c.count ?? 0) - 3) };
        const images = all(out).map((n) => (n.type === "image" ? n.src : n.type === "avatar" ? n.src ?? picture(jisr.state.user(n.userId) ?? { id: n.userId }) : null)).filter(Boolean);
        return { label: flat(out).replace(/\s*\n\s*/g, " · ").replace(/\*\*/g, "") || name, images, more: Math.max(0, images.length - 3) };
      },
      async onPress({ user }) {
        const out = await node(user);
        const actions = all(out).filter((n) => n.action && !n.disabled);
        const press = (action, value) => { const e = clicked(slot, id, action, { userId: user, value }), meta = fixedParts.get(id); return (meta?.onAction ?? meta?.onClick)?.(e); };
        if (actions.length === 1) return void press(actions[0].action);
        if (out) jisr.window({ title: name, body: dress(Array.isArray(out) ? { type: "stack", children: out } : out), onAction: press });
      },
    });
    profileParts.set(key, button);
    return cleanup(() => void (profileParts.get(key) === button && profileParts.delete(key) && button.remove()));
  };
  const offProfile = (kind) => (id) => { const b = profileParts.get(`${kind}:${id}`); if (!b) return false; b.remove(); return profileParts.delete(`${kind}:${id}`); };
  const badgeList = [];
  const badgesOf = (userId, guildId = "") => badgeList.flatMap((b) => { const at = { userId, guildId }; if (b.shouldShow && !guard(b.shouldShow, at)) return []; return b.getBadges ? guard(b.getBadges, at) ?? [] : [b]; }).sort((a, b) => (a.position ?? 1) - (b.position ?? 1));
  const badges = {
    BadgePosition: { START: 0, END: 1 }, BadgeRarity: { COMMON: 1, RARE: 2, EPIC: 3, MYTHIC: 5 },
    addProfileBadge(badge) {
      badgeList.push(badge);
      if (!profileParts.has("badges")) profileParts.set("badges", jisr.button({
        id: "badges", place: "profile", label: name,
        show: ({ user }) => { const all = badgesOf(user); return all.length ? { label: all.map((b) => b.description ?? b.name).filter(Boolean).slice(0, 4).join(" · "), images: all.map((b) => b.iconSrc ?? b.largeIconSrc).filter((u) => u?.startsWith("https://")), more: Math.max(0, all.length - 3) } : null; },
        onPress: ({ user }) => { const all = badgesOf(user); jisr.window({ title: name, size: "sm", body: { type: "stack", gap: 10, children: all.map((b) => ({ type: "row", gap: 10, children: [b.iconSrc?.startsWith("https://") && { type: "image", src: b.iconSrc, size: 24 }, { type: "text", text: b.description ?? b.name ?? "" }].filter(Boolean) })) } }); },
      }));
    },
    removeProfileBadge(badge) { const at = badgeList.indexOf(badge); if (at < 0) return false; badgeList.splice(at, 1); if (!badgeList.length) { profileParts.get("badges")?.remove(); profileParts.delete("badges"); } return true; },
    get: badgesOf, list: () => [...badgeList],
  };

  // ---- right-click menus ----
  const PLACES = { "user-context": "user-menu", "channel-context": "channel-menu", "guild-context": "server-menu", "gdm-context": "channel-menu", "thread-context": "channel-menu", "channel-category-context": "channel-menu", "guild-header-popout": "server-menu", message: "message-menu" };
  const patches = []; // { nav, patch }
  const added = []; // { nav, item }
  const popovers = new Map();
  const drawnPlaces = new Set();
  let rows = new Map(); // a row's id -> what a press runs, for the menu that is open
  const about = (place, target) => {
    const c = target.channel ? channel(target.channel) : undefined, active = jisr.state.active();
    return {
      messageId: target.message, channelId: target.channel ?? (target.user ? active ?? undefined : undefined), userId: target.user ?? (place === "channel-menu" && c?.type === 1 ? c.recipient_ids?.[0] : undefined),
      guildId: target.server ?? c?.guild_id ?? (target.user && active ? channel(active)?.guild_id : undefined),
    };
  };
  const usable = (r, ctx) => r && !r.separator && r.type !== "separator" && !r.disabled && r.native === undefined && (!r.requires || !!ctx[`${r.requires.split("-")[0]}Id`]);
  const openRows = (place, target) => {
    const base = about(place, target), found = [];
    const navs = Object.keys(PLACES).filter((n) => PLACES[n] === place);
    const c = target.channel ? channel(target.channel) : undefined;
    const fits = (nav) => navs.includes(nav) && (place !== "channel-menu" || (c?.type === 4 ? nav === "channel-category-context" : c?.type === 3 ? nav === "gdm-context" : c?.type >= 10 && c.type <= 12 ? nav === "thread-context" : nav === "channel-context"));
    for (const { nav, item } of added) {
      if (!fits(nav)) continue;
      const change = item.render ? guard(item.render, { ...base, navId: nav }) : {};
      if (change) found.push({ ...item, ...change });
    }
    for (const { nav, patch } of patches) {
      if (!fits(nav)) continue;
      // The ids plugins look for to place their rows; Jisr's go last whatever they pick
      const children = [["edit-channel", "edit-category", "close-dm", "leave", "copy-id", "channel-copy-link", "open-native-link", "mark-channel-read", "copy-text", "copy-link", "copy-native-link", "user-profile", "mute-channel", "invite-people", "leave-guild", "block", "note", "message-user", "devmode-copy-id", "reply", "privacy"].map((id) => ({ id, native: 1 }))];
      guard(patch, children, { ...base, navId: nav });
      found.push(...children.flat(3));
    }
    if (place === "message-menu") {
      const message = jisr.state.message(target.message);
      if (message) found.push(...pressable(message.id));
      if (message) for (const [id, render] of popovers) { const b = guard(render, message); if (b && !b.separator) found.push({ id, ...b, danger: b.dangerous }); }
    }
    rows = new Map();
    const list = [];
    const take = (r, path, label) => {
      if (!usable(r, base)) return;
      const id = path + (r.id ?? r.label), title = (label ? `${label} › ` : "") + (r.label ?? r.id) + (r.checked ? " ✓" : "");
      if (r.children?.length) for (const child of r.children.flat()) take(child, id + "/", path || !flatOne ? title : "");
      else if (r.onClick) (rows.set(id, r.onClick), list.push({ id, label: title, danger: r.danger || r.color === "danger" }));
    };
    const top = found.filter((r) => usable(r, base) && (r.onClick || r.children?.length));
    const flatOne = top.length === 1;
    top.forEach((r) => take(r, "", ""));
    if (!list.length) return null;
    if (flatOne) return top[0].children?.length ? { label: top[0].label ?? name, items: list } : { ...list[0], items: [] };
    return { label: name, items: list };
  };
  const pressRow = (place) => (target, item) => {
    const row = item ?? [...rows.keys()][0], base = about(place, target);
    return rows.get(row)?.({ slot: "contextMenu", owner: name, id: row, item: row, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...base });
  };
  // Buttons over a message, one for each, as the bar there has no menus of its own
  const overMessage = (id, render, look) => {
    const now = ({ message }) => { const m = jisr.state.message(message); return m && guard(render, m); };
    popoverButtons.get(id)?.remove();
    const b = jisr.button({ id: `bar-${id}`, place: "message-bar", label: look.label ?? id, icon: icon(look.icon) ?? "Star", danger: look.danger, visible: (t) => { const b = now(t); return !!b && !b.disabled; }, onPress: (t) => now(t)?.onClick?.({ slot: "messagePopover", owner: name, id, messageId: t.message, channelId: t.channel, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false }) });
    popoverButtons.set(id, b);
  };
  const popoverButtons = new Map();
  const needPlace = (nav) => {
    const place = PLACES[nav];
    if (!place || drawnPlaces.has(place)) return;
    drawnPlaces.add(place);
    jisr.button({ id: place, place, label: name || "Jisr", rows: (t) => openRows(place, t), onPress: pressRow(place) });
  };
  const drop = (list, test) => { const at = list.findIndex(test); return at >= 0 && !!list.splice(at, 1); };
  const contextMenus = {
    add(nav, item) { needPlace(nav); const entry = { nav, item: { ...item } }; added.push(entry); return cleanup(() => void drop(added, (e) => e === entry)); },
    update(nav, id, change) { const e = added.find((e) => e.nav === nav && e.item.id === id); return !!e && !!Object.assign(e.item, change); },
    remove: (nav, id) => drop(added, (e) => e.nav === nav && e.item.id === id),
    list: () => [],
    addPatch(nav, patch) { for (const n of [].concat(nav)) (needPlace(n), patches.push({ nav: n, patch })); },
    removePatch: (nav, patch) => (Array.isArray(nav) ? nav.map((n) => contextMenus.removePatch(n, patch)) : drop(patches, (p) => p.nav === nav && p.patch === patch)),
    addGlobalPatch: missing("a row in every menu"), removeGlobalPatch: () => false,
    findGroupChildrenByChildId(id, children, part = false) {
      const ids = [].concat(id);
      for (const group of children ?? []) {
        if (Array.isArray(group)) { const found = contextMenus.findGroupChildrenByChildId(ids, group, part); if (found) return found; continue; }
        if (group?.id && ids.some((i) => (part ? String(group.id).includes(i) : group.id === i))) return children;
      }
      return null;
    },
  };

  // ---- buttons ----
  // Icons Discord does not have
  const ICONS = {
    "ghost.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"24\" height=\"24\"><path d=\"M12 4a7 7 0 0 0-7 7v8.62a.4.4 0 0 0 .594.35l.943-.523a4 4 0 0 1 3.927.023l.544.311a2 2 0 0 0 1.984 0l.544-.31a4 4 0 0 1 3.927-.024l.943.523a.4.4 0 0 0 .594-.35V11a7 7 0 0 0-7-7m-9 7a9 9 0 0 1 18 0v8.62c0 1.83-1.966 2.987-3.565 2.099l-.943-.524a2 2 0 0 0-1.964.012l-.543.31a4 4 0 0 1-3.97 0l-.543-.31a2 2 0 0 0-1.964-.012l-.942.524C4.966 22.607 3 21.45 3 19.62zm7.5-.5a1.5 1.5 0 1 1-3 0a1.5 1.5 0 0 1 3 0M15 12a1.5 1.5 0 1 0 0-3a1.5 1.5 0 0 0 0 3\"/></svg>",
    "user-area/game-controller.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"M3.06 20.4q-1.53 0-2.37-1.065T.06 16.74l1.26-9q.27-1.8 1.605-2.97T6.06 3.6h11.88q1.8 0 3.135 1.17t1.605 2.97l1.26 9q.21 1.53-.63 2.595T20.94 20.4q-.63 0-1.17-.225T18.78 19.5l-2.7-2.7H7.92l-2.7 2.7q-.45.45-.99.675t-1.17.225Zm14.94-7.2q.51 0 .855-.345T19.2 12q0-.51-.345-.855T18 10.8q-.51 0-.855.345T16.8 12q0 .51.345.855T18 13.2Zm-2.4-3.6q.51 0 .855-.345T16.8 8.4q0-.51-.345-.855T15.6 7.2q-.51 0-.855.345T14.4 8.4q0 .51.345.855T15.6 9.6ZM6.9 13.2h1.8v-2.1h2.1v-1.8h-2.1v-2.1h-1.8v2.1h-2.1v1.8h2.1v2.1Z\"/></svg>",
    "user-area/game-controller-slash.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><mask id=\"slash\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"24\" height=\"24\"><path fill=\"#fff\" d=\"M0 0h24v24H0z\"/><path fill=\"#000\" d=\"M23.27 4.73 19.27.73-.27 20.27l4 4Z\"/></mask><path mask=\"url(#slash)\" d=\"M3.06 20.4q-1.53 0-2.37-1.065T.06 16.74l1.26-9q.27-1.8 1.605-2.97T6.06 3.6h11.88q1.8 0 3.135 1.17t1.605 2.97l1.26 9q.21 1.53-.63 2.595T20.94 20.4q-.63 0-1.17-.225T18.78 19.5l-2.7-2.7H7.92l-2.7 2.7q-.45.45-.99.675t-1.17.225Zm14.94-7.2q.51 0 .855-.345T19.2 12q0-.51-.345-.855T18 10.8q-.51 0-.855.345T16.8 12q0 .51.345.855T18 13.2Zm-2.4-3.6q.51 0 .855-.345T16.8 8.4q0-.51-.345-.855T15.6 7.2q-.51 0-.855.345T14.4 8.4q0 .51.345.855T15.6 9.6ZM6.9 13.2h1.8v-2.1h2.1v-1.8h-2.1v-2.1h-1.8v2.1h-2.1v1.8h2.1v2.1Z\"/><path d=\"M22.7 2.7a1 1 0 0 0-1.4-1.4l-20 20a1 1 0 1 0 1.4 1.4Z\"/></svg>",
    "platform/mobile.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-250 0 1500 1500\"><path d=\"M 187 0 L 813 0 C 916.277 0 1000 83.723 1000 187 L 1000 1313 C 1000 1416.277 916.277 1500 813 1500 L 187 1500 C 83.723 1500 0 1416.277 0 1313 L 0 187 C 0 83.723 83.723 0 187 0 Z M 125 1000 L 875 1000 L 875 250 L 125 250 Z M 500 1125 C 430.964 1125 375 1180.964 375 1250 C 375 1319.036 430.964 1375 500 1375 C 569.036 1375 625 1319.036 625 1250 C 625 1180.964 569.036 1125 500 1125 Z\"/></svg>",
    "platform/desktop.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"M4 2.5c-1.103 0-2 .897-2 2v11c0 1.104.897 2 2 2h7v2H7v2h10v-2h-4v-2h7c1.103 0 2-.896 2-2v-11c0-1.103-.897-2-2-2H4Zm16 2v9H4v-9h16Z\"/></svg>",
    "platform/web.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2Zm-1 17.93c-3.95-.49-7-3.85-7-7.93 0-.62.08-1.21.21-1.79L9 15v1c0 1.1.9 2 2 2v1.93Zm6.9-2.54c-.26-.81-1-1.39-1.9-1.39h-1v-3c0-.55-.45-1-1-1H8v-2h2c.55 0 1-.45 1-1V7h2c1.1 0 2-.9 2-2v-.41c2.93 1.19 5 4.06 5 7.41 0 2.08-.8 3.97-2.1 5.39Z\"/></svg>",
    "platform/vr.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"M8.46 8.64a1 1 0 0 1 1 1c0 .44-.3.8-.72.92l-.11.07c-.08.06-.2.19-.2.41a.99.99 0 0 1-.98.86h-.06a1 1 0 0 1-.94-1.05l.02-.32c.05-1.06.92-1.9 1.99-1.9ZM15.55 5a5.5 5.5 0 0 1 5.15 3.67h.3a2 2 0 0 1 2 2v3.18a2 2 0 0 1-2 1.99h-.2A4.54 4.54 0 0 1 16.55 19a4.45 4.45 0 0 1-3.6-1.83 1.2 1.2 0 0 0-1.9 0 4.44 4.44 0 0 1-3.9 1.82 4.54 4.54 0 0 1-3.94-3.15H3a2 2 0 0 1-2-2v-3.18c0-1.1.9-1.99 2-1.99h.3A5.5 5.5 0 0 1 8.46 5h7.09Zm-7.1 2C6.6 7 5.06 8.5 4.97 10.41l-.02.66v3.18c0 1.43 1.05 2.66 2.34 2.74.85.06 1.63-.32 2.14-1.01a3.2 3.2 0 0 1 2.57-1.3c1 0 1.97.48 2.57 1.3.5.69 1.3 1.08 2.14 1.01 1.3-.08 2.34-1.31 2.34-2.74l-.02-3.84a3.54 3.54 0 0 0-3.49-3.43H8.45Z\"/></svg>",
  };
  const iconOf = (path) => ICONS[path?.replace(/^[a-z]+\//, "")] ?? ICONS[path];
  const drawnIcon = (path) => iconOf(path) ?? path;
  const icon = (path) => iconOf(path) ?? path?.replace(/^icons\//, "").replace(/\.svg$/, "");
  const SLOTS = { composer: "chatBox", titlebar: "headerBar", account: "userArea", servers: "serverList" };
  const slot = (place) => {
    const held = new Map();
    const face = (m) => { const now = typeof m === "function" ? guard(m) : m.render ? guard(m.render) : m; return now ?? {}; };
    const it = {
      add(id, meta = {}) {
        let m = meta;
        const button = jisr.button({
          id, place,
          label: () => (face(m).node ? flat(face(m).node) : face(m).tooltip ?? face(m).label ?? face(m).text ?? id),
          icon: () => icon(face(m).icon ?? m.icon),
          color: () => face(m).tint ?? null,
          active: () => !!(face(m).active || (place === "composer" && ["brand", "positive", "danger"].includes(face(m).color)) || face(m).redGlow || face(m).selected),
          onPress: () => { const e = clicked(SLOTS[place] ?? place, id, undefined); return (face(m).onClick ?? face(m).onAction)?.(e); },
        });
        held.set(id, { button, change: (p) => ((m = typeof m === "function" ? { ...face(m), ...p } : { ...m, ...p }), jisr.redraw()) });
        return cleanup(() => it.remove(id));
      },
      update: (id, p) => (held.get(id)?.change(p), held.has(id)),
      remove: (id) => (held.get(id)?.button.remove(), held.delete(id)),
      list: () => [...held.keys()].map((id) => ({ slot: place, id, owner: name, target: "", meta: {} })),
      // The rows of the menu, in a small window
      openMenu(id, items) {
        const now = () => (typeof items === "function" ? items() : items) ?? [];
        const body = () => ({ type: "stack", gap: 6, children: now().map((i) => ({ type: "button", id: i.id, label: (i.checked === undefined ? "" : i.checked ? "✓ " : "　 ") + i.label, disabled: i.disabled, action: i.id })) });
        const w = jisr.window({ title: name, size: "sm", body: body(), onAction: (action) => { const i = now().find((i) => i.id === action); guard(i?.action, clicked(SLOTS[place] ?? place, id, undefined, { item: action })); if (i?.checked === undefined && !i?.dontCloseOnAction) w.close(); else w.update({ body: body() }); } });
        return true;
      },
    };
    return it;
  };
  const headerBar = slot("titlebar");
  headerBar.addHeaderBarButton = headerBar.addChannelToolbarButton = headerBar.add;
  const nothing = (what) => new Proxy({}, { get: (_, k) => (k === "remove" || k === "update" || String(k).startsWith("remove") ? () => false : missing(what)) });
  const chatBox = slot("composer");
  const ui = {
    contextMenus, modals, headerBar, userArea: slot("account"), serverList: slot("servers"),
    messagePopover: {
      add: (id, m = {}) => (needPlace("message"), popovers.set(id, (message) => ({ ...m, onClick: (e) => m.onClick?.({ ...e, messageId: message.id, channelId: message.channel_id }) })), cleanup(() => popovers.delete(id))), list: () => [], update: () => false, openMenu: missing("a menu over messages"), remove: (id) => popovers.delete(id),
      addMessagePopoverButton: (id, render) => (needPlace("message"), void popovers.set(id, render)), removeMessagePopoverButton: (id) => popovers.delete(id), overMessage, removeOverMessage: (id) => { const b = popoverButtons.get(id); b?.remove(); return popoverButtons.delete(id); },
    },
    chatBox, chatButtons: chatBox, expressionPicker: nothing("a button in the emoji picker"), gifPicker: nothing("a button in the GIF picker"),
    messageDecorations: { ...besideFixed, addMessageDecoration: beside.add, removeMessageDecoration: (id) => beside.remove(id) || besideFixed.remove(id), refresh: () => jisr.refresh("name") },
    messageAccessories: { ...underFixed, addMessageAccessory: (id, render, _, onAction) => void under.add(id, render, { onAction }), removeMessageAccessory: under.remove },
    memberList: nothing("a row in the member list"),
    nicknameIcons: { addNicknameIcon: onProfile("icon"), removeNicknameIcon: offProfile("icon"), add: onProfile("icon"), remove: offProfile("icon"), update: () => false, list: () => [], openMenu: () => false },
    profileSections: { addProfileSection: onProfile("section"), removeProfileSection: offProfile("section"), add: onProfile("section"), remove: offProfile("section"), update: () => false, list: () => [], openMenu: () => false },
    profileCollections: { addProfileCollection: onProfile("collection"), removeProfileCollection: offProfile("collection") }, overlay: { viewport: () => null, draw: missing("drawing over the window") },
    list: () => [], counts: () => ({}), setHidden: () => false,
  };

  // ---- messages ----
  const emojis = (text) => [...String(text).matchAll(/<(a?):(\w+):(\d+)>/g)].map(([, a, n, id]) => ({ id, name: n, originalName: n, animated: !!a }));
  const sendHooks = [], editHooks = [], hook = (list) => (fn) => (list.push(fn), cleanup(() => { const at = list.indexOf(fn); if (at >= 0) list.splice(at, 1); }));
  const cancelled = (out) => out?.cancel === true;
  const beforeMessage = (body) => {
    const { channel_id: channelId } = body, c = channel(channelId) ?? { id: channelId };
    const message = { content: body.content ?? "", flags: body.flags ?? 0, tts: body.tts, nonce: body.nonce, stickerIds: body.sticker_ids ?? [], messageReference: body.message_reference, validNonShortcutEmojis: emojis(body.content), invalidEmojis: [] };
    const uploads = body.attachments ?? [], was = { content: message.content, flags: message.flags };
    const o = { uploads, command: null, location: "chat_input", stickerIds: message.stickerIds, stickers: message.stickerIds, messageReference: message.messageReference, channelId, content: message.content };
    for (const fn of [plugin?.onBeforeMessageSend, ...sendHooks]) if (fn && cancelled(guard(fn.bind(plugin), channelId, message, o, { uploads, hasStickers: message.stickerIds.length > 0, content: message.content, channel: c }))) return false;
    if (message.content !== was.content) body.content = message.content;
    if (message.flags !== was.flags) body.flags = message.flags;
    if (body.sticker_ids && message.stickerIds.length !== body.sticker_ids.length) body.sticker_ids = message.stickerIds;
  };
  const beforeEdit = (body) => {
    if (typeof body.content !== "string") return;
    const message = { content: body.content, validNonShortcutEmojis: emojis(body.content), invalidEmojis: [] };
    for (const fn of [plugin?.onBeforeMessageEdit, ...editHooks]) if (fn && cancelled(guard(fn.bind(plugin), body.channel_id, "", message))) return false;
    if (message.content !== body.content) body.content = message.content;
  };
  const botMessage = (channelId, m) => {
    const parts = typeof m === "string" ? [m] : [m.title && `**${m.title}**`, m.content, ...(m.embeds ?? []).flatMap((e) => [e.title && `**${e.title}**`, e.description, ...(e.fields ?? []).map((f) => `**${f.name}** ${f.value}`)])];
    jisr.reply(channelId, parts.filter(Boolean).join("\n"));
    return { channel_id: channelId };
  };

  // ---- commands ----
  const T = { SUB_COMMAND: 1, SUB_COMMAND_GROUP: 2, STRING: 3, INTEGER: 4, BOOLEAN: 5, USER: 6, CHANNEL: 7, ROLE: 8, MENTIONABLE: 9, NUMBER: 10, ATTACHMENT: 11 };
  // Something typed wrong is for the user to read, not a fault of the plugin
  class Typo extends Error {}
  const typed = (o, text, inside) => {
    if (o.type === T.ROLE && !/\d{15,}/.test(text)) { const r = inside?.roles.find((r) => r.name.toLowerCase() === text.replace(/^@/, "").toLowerCase()); if (!r) throw new Typo(`${o.name}: ?`); return r.id; }
    if (o.choices) { const c = o.choices.find((c) => [c.value, c.name].some((v) => String(v).toLowerCase() === text.toLowerCase())); if (!c) throw new Typo(`${o.name}: ${o.choices.map((c) => c.name).join(", ")}`); return c.value; }
    if (o.type === T.INTEGER || o.type === T.NUMBER) { const n = Number(text); if (!Number.isFinite(n)) throw new Typo(`${o.name} is a number`); return n; }
    if (o.type === T.BOOLEAN) return /^(true|yes|on|1)$/i.test(text);
    if ([T.USER, T.CHANNEL, T.ROLE, T.MENTIONABLE].includes(o.type)) return /\d{15,}/.exec(text)?.[0] ?? text;
    return text;
  };
  const parse = (list, text, inside) => {
    const found = [], named = new RegExp(`(?:^|\\s)(${list.map((o) => o.name).join("|") || "$^"}):("([^"]*)"|\\S+)`, "g");
    text = text.replace(named, (_, n, v, quoted) => (found.push([list.find((o) => o.name === n), quoted ?? v]), " ")).trim();
    const left = list.filter((o) => !found.some(([f]) => f === o));
    const lastText = left.filter((o) => o.type === T.STRING && !o.choices).at(-1);
    for (const o of left) {
      if (!text) break;
      const [, word, rest] = o === lastText && left.at(-1) === o ? [, text, ""] : /^(\S+)\s*([^]*)$/.exec(text);
      found.push([o, word]);
      text = rest;
    }
    const need = list.find((o) => o.required && !found.some(([f]) => f === o));
    if (need) throw new Typo(`${need.name}: ${need.description ?? "?"}`);
    return found.map(([o, v]) => ({ type: o.type, name: o.name, value: typed(o, v, inside), focused: undefined, options: [] }));
  };
  // In Discord's own `/` list only for plugins people write. The user wants none from those that come with Jisr
  const inList = globalThis.__api === true;
  delete globalThis.__api;
  const listed = (c) => {
    const name = c.name.toLowerCase().replace(/\s+/g, "-"), subs = (c.options ?? []).filter((o) => o.type === T.SUB_COMMAND);
    if (subs.length) return subs.flatMap((sub) => listed({ ...c, name: `${name}-${sub.name}`, description: sub.description, options: sub.options, execute: (args, ctx) => (sub.execute ? sub.execute(args, ctx) : c.execute([{ type: T.SUB_COMMAND, name: sub.name, value: undefined, options: args }], ctx)) }));
    return [{
      slash: true, name, description: c.description ?? "", options: (c.options ?? []).map((o) => ({ name: o.name, description: o.description ?? "", type: o.type, required: o.required, choices: o.choices?.map((x) => ({ name: x.name ?? x.label, value: x.value })) })),
      async run(_, { args, channel: id }) {
        const list = args.map((a) => ({ type: c.options.find((o) => o.name === a.name)?.type, name: a.name, value: a.value, focused: undefined, options: [] }));
        const out = await c.execute.call(plugin, list, { channel: channel(id) ?? { id }, guild: guild(channel(id)?.guild_id) });
        return out?.content ? { send: out.content } : undefined;
      },
    }];
  };
  const command = (c) => ({
    name: c.name.toLowerCase().replace(/\s+/g, "-"), description: c.description ?? "",
    run: (text, at) => execute(c, text, at).catch((err) => { if (err instanceof Typo) return `⚠️ ${err.message}`; throw err; }),
  });
  const execute = async (c, text, { channel: id }) => {
      const ctx = { channel: channel(id) ?? { id }, guild: guild(channel(id)?.guild_id) };
      if (!c.options && c.usage !== undefined) {
        const out = await c.execute({ channelId: id, content: `/${c.name} ${text}`, rawArgs: text, args: text.split(/\s+/).filter(Boolean), message: {} });
        if (out?.reply) return out.reply;
        if (out?.content) await RestAPI.post({ url: `/channels/${id}/messages`, body: { content: out.content } });
        return;
      }
      let run = c.execute, list = c.options ?? [], args;
      if (list[0]?.type === T.SUB_COMMAND) {
        const [, which = "", rest = ""] = /^(\S*)\s*([^]*)$/.exec(text), sub = list.find((o) => o.name === which);
        if (!sub) return list.map((o) => `${c.name} ${o.name} — ${o.description}`).join("\n");
        run = sub.execute ?? run;
        args = [{ type: T.SUB_COMMAND, name: sub.name, value: undefined, focused: undefined, options: parse(sub.options ?? [], rest, ctx.guild) }];
        if (sub.execute) args = args[0].options;
      } else args = parse(list, text, ctx.guild);
      const out = await run.call(plugin, args, ctx);
      if (out?.content && (c.inputType ?? 1) === 1) await RestAPI.post({ url: `/channels/${id}/messages`, body: { content: out.content } });
  };
  let last = 0n;
  const commandsNow = [], ownCommands = [];
  const commands = {
    register(c) { const added = inList ? listed(c) : [command(c)]; commands.unregister(c.name); commandsNow.push(...added); jisr.recommand([...ownCommands, ...commandsNow]); return cleanup(() => commands.unregister(c.name)); }, unregister(n) { const at = commandsNow.findIndex((c) => [c.name, c.name.replace(/-[^-]+$/, "")].includes(n.toLowerCase().replace(/\s+/g, "-"))); if (at < 0) return false; const key = commandsNow[at].name; for (let i = commandsNow.length - 1; i >= 0; i--) if (commandsNow[i].name === key || commandsNow[i].name.startsWith(`${key}-`)) commandsNow.splice(i, 1); jisr.recommand([...ownCommands, ...commandsNow]); return true; }, list: () => [], sendBotMessage: botMessage,
    findOption: (args, n, other) => args.find((a) => a.name === n)?.value ?? other,
    generateId: () => { const now = (BigInt(Date.now()) - 1420070400000n) << 22n; return String((last = now > last ? now : last + 1n)); },
    prepareOption: (o) => ((o.displayName ??= o.name), (o.displayDescription ??= o.description), o),
    ApplicationCommandType: { CHAT_INPUT: 1, USER: 2, MESSAGE: 3, PRIMARY_ENTRY_POINT: 4 }, ApplicationCommandInputType: { BUILT_IN: 0, BUILT_IN_TEXT: 1, BUILT_IN_INTEGRATION: 2, BOT: 3, PLACEHOLDER: 4 }, ApplicationCommandOptionType: T, DraftType: { ChannelMessage: 0 },
    uploads: { getUpload: () => undefined, getUploads: () => [], getFirstUpload: () => null, getUploadCount: () => 0, clearAll() {} },
    OptionalMessageOption: { name: "message", description: "Your message", type: 3, required: false }, RequiredMessageOption: { name: "message", description: "Your message", type: 3, required: true },
  };

  // ---- kept data ----
  const storage = { get: (k, other) => jisr.storage.get(k) ?? other, set: (k, v) => jisr.storage.set(k, v), delete: (k) => jisr.storage.set(k, null) };
  const shelf = (prefix) => {
    // A Map or a Set is kept as what it is, as the original's store does. JSON alone would empty it
    const pack = (v) => JSON.parse(JSON.stringify(v, (_, one) => (one instanceof Map ? { $map: [...one] } : one instanceof Set ? { $set: [...one] } : one)) ?? "null");
    const open = (v) => {
      if (!v || typeof v !== "object") return v;
      if (Array.isArray(v)) return v.map(open);
      if (Array.isArray(v.$map)) return new Map(v.$map.map(([k, one]) => [k, open(one)]));
      if (Array.isArray(v.$set)) return new Set(v.$set.map(open));
      return Object.fromEntries(Object.entries(v).map(([k, one]) => [k, open(one)]));
    };
    // What was emptied before that was fixed is as good as never kept
    const lost = (k, v) => /^relationship-notifier-(guilds|groups)-/.test(k) && v && !Array.isArray(v.$map);
    const all = () => { const o = jisr.storage.get(prefix) ?? {}; return Object.fromEntries(Object.entries(o).filter(([k, v]) => !lost(k, v)).map(([k, v]) => [k, open(v)])); }, save = (o) => jisr.storage.set(prefix, pack(o)), key = (k) => (typeof k === "string" ? k : JSON.stringify(k));
    const it = {
      get: async (k) => all()[key(k)], set: async (k, v) => { const o = all(); o[key(k)] = v; save(o); },
      getMany: async (ks) => { const o = all(); return ks.map((k) => o[key(k)]); }, setMany: async (es) => { const o = all(); for (const [k, v] of es) o[key(k)] = v; save(o); },
      update: async (k, fn) => it.set(k, await fn(all()[key(k)])), del: async (k) => { const o = all(); delete o[key(k)]; save(o); }, delMany: async (ks) => { const o = all(); for (const k of ks) delete o[key(k)]; save(o); },
      clear: async () => save({}), keys: async () => Object.keys(all()), values: async () => Object.values(all()), entries: async () => Object.entries(all()),
    };
    return it;
  };

  const say = (data) => (typeof data === "string" ? jisr.toast(data) : jisr.toast([data.title, data.body].filter(Boolean).join("\n")));
  const link = (url) => { if (/^https:\/\/(?:ptb\.|canary\.)?discord\.com\/channels\//.test(url)) url = url.replace(/^https:\/\/[^/]+/, "discord://-"); jisr.open(url); };
  const native = {
    showToast: (text) => jisr.toast(String(text)), copyToClipboard: (text) => (jisr.copy(text), true), openExternal: link,
    openChannel: (c, g, m) => (jisr.open(`discord://-/channels/${g || "@me"}/${c}${m ? `/${m}` : ""}`), true),
    resolveTimeZone: (zone, ms) => zoneAt(zone || undefined, ms),
    speak: (text, rate = 1) => jisr.speak(text, (rate - 1) * 50),
    selfVoiceState: () => { const v = jisr.state.voice(jisr.state.me()?.id); return v ? { mute: !!v.self_mute, deaf: !!v.self_deaf } : null; }, selfVideo: () => { const v = jisr.state.voice(jisr.state.me()?.id); return v ? !!v.self_video : null; },
    getDebugInfo: () => ({ gitHash: "", os: jisr.os, arch: "x86_64", exe: "", totalPlugins: 0, enabledCount: 0, enabledPlugins: [], userplugins: [], extensionCounts: {}, badgeCount: 0, noticeCount: 0, styleCount: 0, commandCount: 0, summary: "" }),
  };

  // ---- notices ----
  const shownNotices = [];
  const notices = {
    NoticeColors: Object.fromEntries(["DEFAULT", "NEUTRAL", "BRAND", "WARNING", "DANGER", "INFO", "STREAMER_MODE", "CUSTOM", "SPOTIFY", "PREMIUM_TIER_0", "PREMIUM_TIER_1", "PREMIUM_TIER_2"].map((c) => [c, c])),
    show(first, buttonText, callback) {
      const o = typeof first === "string" ? { message: first, buttonText, callback } : first;
      const id = o.id ?? `notice-${shownNotices.length}-${Date.now()}`, color = o.color ?? "DEFAULT";
      notices.dismiss(id);
      const entry = { id, owner: name, color, message: o.message, buttonText: o.buttonText ?? "" };
      const gone = () => { const at = shownNotices.indexOf(entry); if (at >= 0) shownNotices.splice(at, 1); };
      entry.close = jisr.notice({ text: o.message, button: o.buttonText ?? "", color: { WARNING: "warn", DANGER: "danger", BRAND: "brand", INFO: "brand" }[color] ?? "", onPress: () => { gone(); if (o.callback) guard(o.callback, { event: { id, owner: name, color }, dismiss() {} }); } });
      shownNotices.push(entry);
      return id;
    },
    dismiss(which) { const id = which?.id ?? which, at = id === undefined ? shownNotices.length - 1 : shownNotices.findIndex((n) => n.id === id); if (at < 0) return false; shownNotices.splice(at, 1)[0].close(); return true; },
    pop: () => { const n = shownNotices.at(-1); if (n) notices.dismiss(n); return n; },
    current: () => shownNotices.at(-1), list: () => [...shownNotices],
  };

  // ---- the account's settings, which Discord keeps as a protobuf ----
  // group: [number, { name: [number, kind, fallback] }]. A kind with a `?` is wrapped in a message of its own
  const PROTO = {
    textAndImages: [6, { renderSpoilers: [4, "text?"], showCommandSuggestions: [8, "bool?", true], inlineAttachmentMedia: [9, "bool?", true], inlineEmbedMedia: [10, "bool?", true], gifAutoPlay: [11, "bool?", true], renderEmbeds: [12, "bool?", true], renderReactions: [13, "bool?", true], animateEmoji: [14, "bool?", true], animateStickers: [15, "int?"], enableTtsCommand: [16, "bool?", true], messageDisplayCompact: [17, "bool?", false] }],
    notifications: [7, { showInAppNotifications: [1, "bool?", true], notifyFriendsOnGoLive: [2, "bool?", false], quietMode: [5, "bool?", false] }],
    privacy: [8, { recentGamesEnabled: [24, "bool?", true] }],
    status: [11, { status: [1, "text?", "online"], customStatus: [2, { text: [1, "text"], emojiId: [2, "id"], emojiName: [3, "text"], expiresAtMs: [4, "id"], createdAtMs: [5, "id"] }], showCurrentGame: [3, "bool?", true], statusExpiresAtMs: [4, "id"], statusCreatedAtMs: [5, "id?"] }],
    localization: [12, { locale: [1, "text?", "en-US"], timezoneOffset: [2, "int?"] }],
    appearance: [13, { theme: [1, "int"], developerMode: [2, "bool"], clientThemeSettings: [3, { backgroundGradientPresetId: [2, "int?"] }], timestampHourCycle: [9, "int"], uiDensity: [12, "int"] }],
    guildFolders: [14, { folders: [1, [{ guildIds: [1, "ids"], id: [2, "int?"], name: [3, "text?"], color: [4, "int?"] }]], guildPositions: [2, "ids"] }],
  };
  const varint = (bytes, at) => { let v = 0n, shift = 0n, b; do { b = bytes[at++]; v |= BigInt(b & 127) << shift; shift += 7n; } while (b > 127 && at < bytes.length); return [v, at]; };
  /** [number, wire kind, value] of each field. */
  const fields = (bytes) => {
    const out = [];
    for (let at = 0, key, v; at < bytes.length; ) {
      [key, at] = varint(bytes, at);
      const kind = Number(key & 7n);
      if (kind === 0) [v, at] = varint(bytes, at);
      else { let size = kind === 1 ? 8 : kind === 5 ? 4 : 0; if (kind === 2) { [v, at] = varint(bytes, at); size = Number(v); } else if (!size) break; v = bytes.slice(at, at + size); at += size; }
      out.push([Number(key >> 3n), kind, v]);
    }
    return out;
  };
  const number = (v) => { v = BigInt.asUintN(64, BigInt(v)); const out = []; do { const b = Number(v & 127n); v >>= 7n; out.push(v ? b | 128 : b); } while (v); return out; };
  const written = (list) => Uint8Array.from(list.flatMap(([n, kind, v]) => [...number((BigInt(n) << 3n) | BigInt(kind)), ...(kind === 0 ? number(v) : kind === 2 ? [...number(v.length), ...v] : v)]));
  const fixed = (id) => { let v = BigInt(id || 0); return Array.from({ length: 8 }, () => { const b = Number(v & 255n); v >>= 8n; return b; }); };
  const unfixed = (b) => String(b.reduceRight((v, x) => (v << 8n) | BigInt(x), 0n));
  const readKind = (kind, found, other) => {
    if (kind === "ids") return found.flatMap(([, w, v]) => (w === 1 ? [unfixed([...v])] : Array.from({ length: v.length / 8 }, (_, i) => unfixed([...v.slice(i * 8, i * 8 + 8)]))));
    if (Array.isArray(kind)) return found.map(([, , v]) => readAll(kind[0], v));
    const last = found.at(-1)?.[2];
    if (typeof kind === "object") return last && readAll(kind, last);
    if (kind.endsWith("?")) { if (!last) return other; const inner = fields(last).filter(([n]) => n === 1); return inner.length ? readKind(kind.slice(0, -1), inner) : { bool: false, int: 0, text: "", id: "0" }[kind.slice(0, -1)]; }
    if (last === undefined) return other ?? { bool: false, int: 0, text: "", id: "0" }[kind];
    return kind === "bool" ? last !== 0n : kind === "int" ? Number(BigInt.asIntN(64, last)) : kind === "text" ? new TextDecoder().decode(last) : typeof last === "bigint" ? String(last) : unfixed([...last]);
  };
  const readAll = (table, bytes) => { const all = fields(bytes); return Object.fromEntries(Object.entries(table).map(([key, [n, kind, other]]) => [key, readKind(kind, all.filter((f) => f[0] === n), other)])); };
  const writeKind = (n, kind, v) => {
    if (v === undefined || v === null) return [];
    if (kind === "ids") return v.length ? [[n, 2, Uint8Array.from(v.flatMap(fixed))]] : [];
    if (Array.isArray(kind)) return v.map((one) => [n, 2, writeAll(kind[0], one)]);
    if (typeof kind === "object") return [[n, 2, writeAll(kind, v)]];
    if (kind.endsWith("?")) return [[n, 2, written(writeKind(1, kind.slice(0, -1) === "id" ? "int" : kind.slice(0, -1), v))]];
    if (kind === "bool" || kind === "int") return BigInt(v) ? [[n, 0, BigInt(v)]] : [];
    if (kind === "text") return v ? [[n, 2, new TextEncoder().encode(v)]] : [];
    return BigInt(v || 0) ? [[n, 1, Uint8Array.from(fixed(v))]] : [];
  };
  const writeAll = (table, o) => written(Object.entries(table).flatMap(([key, [n, kind]]) => writeKind(n, kind, o[key])));
  const groupBytes = (group) => { const all = jisr.state.settings(); return (all && fields(fromBase64(all)).filter(([n]) => n === PROTO[group][0]).at(-1)?.[2]) || new Uint8Array(); };
  const known = (group, key) => PROTO[group]?.[1][key] ?? missing(`Discord's setting ${group}.${key}`)();
  const THEMES = ["", "dark", "light", "darker", "midnight"];
  const old = {
    theme: () => THEMES[userSettings.getSetting("appearance", "theme")] || "dark", locale: () => userSettings.getSetting("localization", "locale"), status: () => userSettings.getSetting("status", "status"),
    guild_folders: () => userSettings.getSetting("guildFolders", "folders").map((f) => ({ id: f.id, name: f.name, color: f.color, guild_ids: f.guildIds })), developer_mode: () => userSettings.getSetting("appearance", "developerMode"),
    render_embeds: () => userSettings.getSetting("textAndImages", "renderEmbeds"), show_current_game: () => userSettings.getSetting("status", "showCurrentGame"),
  };
  const userSettings = {
    get: (key, other) => (old[key] && jisr.state.settings() ? old[key]() ?? other : other), getAll: () => Object.fromEntries(Object.keys(old).map((k) => [k, userSettings.get(k)])), getProto: () => jisr.state.settings() || null,
    async update(change) { if (Object.keys(change).some((k) => k !== "theme")) return missing("this setting of Discord's")(); await userSettings.updateSetting("appearance", "theme", Math.max(1, THEMES.indexOf(change.theme))); return { status: 200, ok: true }; },
    definitions: () => Object.entries(PROTO).flatMap(([group, [, table]]) => Object.keys(table).map((name) => ({ group, name }))),
    getSetting(group, key) { const [n, kind, other] = known(group, key); return readKind(kind, fields(groupBytes(group)).filter((f) => f[0] === n), other); },
    async updateSetting(group, key, value) {
      const [n, kind] = known(group, key), now = (await jisr.state.loadSettings(), typeof value === "function" ? value(userSettings.getSetting(group, key)) : value);
      const bytes = written([...fields(groupBytes(group)).filter((f) => f[0] !== n), ...writeKind(n, kind, now)]);
      await RestAPI.patch({ url: "/users/@me/settings-proto/1", body: { settings: toBase64(written([[PROTO[group][0], 2, bytes]])) } });
    },
    onChange: (fn) => on("USER_SETTINGS_PROTO_UPDATE", (d) => fn(userSettings.getAll(), d)),
  };

  // ---- files ----
  /** A zip with the files as they are: what plugins save is pictures, which don't get smaller. */
  const zip = (files) => {
    const table = Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? (n >>> 1) ^ 0xedb88320 : n >>> 1; return n >>> 0; });
    const sum = (bytes) => { let c = 0xffffffff; for (const b of bytes) c = table[(c ^ b) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
    const n = (size, ...values) => values.flatMap((v) => Array.from({ length: size }, (_, i) => (v >>> (8 * i)) & 255));
    const parts = [], index = [];
    let at = 0;
    for (const [path, data] of Object.entries(files)) {
      const file = new TextEncoder().encode(path), about = [...n(2, 20, 0x800, 0, 0, 33), ...n(4, sum(data), data.length, data.length), ...n(2, file.length, 0)];
      const head = [...n(4, 0x04034b50), ...about, ...file];
      index.push([...n(4, 0x02014b50), ...n(2, 20), ...about, ...n(2, 0, 0, 0), ...n(4, 0, at), ...file]);
      parts.push(head, data);
      at += head.length + data.length;
    }
    const list = index.flat();
    parts.push(list, [...n(4, 0x06054b50), ...n(2, 0, 0, index.length, index.length), ...n(4, list.length, at), ...n(2, 0)]);
    const out = new Uint8Array(parts.reduce((all, p) => all + p.length, 0));
    let to = 0;
    for (const p of parts) (out.set(p, to), (to += p.length));
    return out;
  };

  // ---- time zones ----
  const zones = new Map();
  /** { valid, timeZone, offsetSeconds, abbreviation } of a zone's name, or of this computer's. */
  const zoneAt = (zone, ms = Date.now()) => { const key = `${zone ?? ""} ${Math.floor(ms / 9e5)}`; if (!zones.has(key)) (zones.size > 500 && zones.clear(), zones.set(key, jisr.timeZone(zone ?? "", ms))); return zones.get(key); };
  globalThis.Intl ??= (() => {
    const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"], MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    /** English only, with the parts that were asked for. */
    function DateTimeFormat(_, o = {}) {
      if (!new.target) return new DateTimeFormat(_, o);
      if (!zoneAt(o.timeZone).valid) throw new RangeError(`Invalid time zone specified: ${o.timeZone}`);
      if (!["weekday", "year", "month", "day", "hour", "minute", "second"].some((k) => o[k])) o = { ...o, year: "numeric", month: "numeric", day: "numeric" };
      this.resolvedOptions = () => ({ locale: "en-US", timeZone: zoneAt(o.timeZone).timeZone, ...o });
      this.formatToParts = (date = new Date()) => {
        const zone = zoneAt(o.timeZone, +date), d = new Date(+date + zone.offsetSeconds * 1000), two = (v, how) => (how === "2-digit" ? String(v).padStart(2, "0") : String(v)), out = [];
        const put = (type, value, between) => { if (out.length) out.push({ type: "literal", value: between }); out.push({ type, value }); }, h12 = o.hour12 ?? !(o.hourCycle === "h23" || o.hourCycle === "h24"), hour = d.getUTCHours();
        if (o.weekday) put("weekday", o.weekday === "long" ? DAYS[d.getUTCDay()] : DAYS[d.getUTCDay()].slice(0, 3), ", ");
        const named = o.month === "long" || o.month === "short";
        if (o.month) put("month", named ? (o.month === "long" ? MONTHS[d.getUTCMonth()] : MONTHS[d.getUTCMonth()].slice(0, 3)) : two(d.getUTCMonth() + 1, o.month), ", ");
        if (o.day) put("day", two(d.getUTCDate(), o.day), named ? " " : "/");
        if (o.year) put("year", o.year === "2-digit" ? String(d.getUTCFullYear()).slice(2) : String(d.getUTCFullYear()), named ? ", " : "/");
        if (o.hour) put("hour", two(h12 ? hour % 12 || 12 : hour, h12 ? o.hour : "2-digit"), ", ");
        if (o.minute) put("minute", two(d.getUTCMinutes(), "2-digit"), ":");
        if (o.second) put("second", two(d.getUTCSeconds(), "2-digit"), ":");
        if (o.hour && h12) put("dayPeriod", hour < 12 ? "AM" : "PM", " ");
        if (o.timeZoneName) put("timeZoneName", zone.abbreviation, " ");
        return out;
      };
      this.format = (date) => this.formatToParts(date).map((p) => p.value).join("");
    }
    return { DateTimeFormat, NumberFormat: function () { return { format: (v) => String(v).replace(/\B(?=(\d{3})+(?!\d))/g, ",") }; } };
  })();

  // ---- sound ----
  /** Plays from the start each time. It can't be stopped or sought. */
  const player = (audio, o = {}) => {
    if (!/^https:/.test(audio)) return missing("a sound that is not on the web")();
    const p = { audio, type: "url", duration: null, time: null, paused: null, muted: null, volume: o.volume ?? 100, speed: o.speed ?? 1, preload: false, persistent: !!o.persistent, play: () => { try { jisr.play(p.audio, p.volume); } catch (err) { if (!o.onError) throw err; o.onError(err); } }, restart: () => p.play(), load() {}, loop() {}, pause() {}, stop() {}, seek() {}, mute: () => (p.volume = 0), unmute: () => (p.volume = o.volume ?? 100), delete() {} };
    return p;
  };

  // ---- the plugin ----
  let plugin;
  const definePlugin = (def) => {
    plugin = def;
    name = def.name;
    const events = {};
    for (const [e, fn] of Object.entries(def.gatewayBefore ?? {})) before(e, fn.bind(def));
    for (const [e, fn] of Object.entries(def.gateway ?? {})) on(e, fn.bind(def));
    for (const [o, fn] of Object.entries(def.gatewaySendBefore ?? {})) beforeSend(o, fn.bind(def));
    for (const [o, fn] of Object.entries(def.gatewaySend ?? {})) gateway.onSend(o, fn.bind(def));
    for (const [nav, patch] of Object.entries(def.contextMenus ?? {})) contextMenus.addPatch(nav, patch);
    if (def.messagePopoverButton) ui.messagePopover.addMessagePopoverButton(def.name, def.messagePopoverButton.render);
    if (def.headerBarButton) headerBar.add(def.name, def.headerBarButton);
    for (const part of ["audioProcessor", "onMessageClick"]) if (def[part]) missing(part)();
    if (def.renderMessageAccessory) under.add(def.name, def.renderMessageAccessory.bind(def));
    if (def.renderMessageDecoration) beside.add(def.name, def.renderMessageDecoration.bind(def));
    if (def.renderMemberListDecorator) memberLines.add(def.name, def.renderMemberListDecorator.bind(def));
    if (def.renderNicknameIcon) onProfile("icon")(def.name, def.renderNicknameIcon.bind(def));
    if (def.renderProfileSection) onProfile("section")(def.name, def.renderProfileSection.render.bind(def));
    if (def.renderProfileCollection) onProfile("collection")(def.name, def.renderProfileCollection.render.bind(def));
    for (const badge of def.userProfileBadges ?? []) badges.addProfileBadge(badge);
    if (def.onBeforeRestRequest) restHooks.push(def.onBeforeRestRequest.bind(def));
    ownCommands.push(...(def.commands ?? []).flatMap((c) => (inList ? listed(c) : [command(c)])));
    const uses = globalThis.__uses ?? {};
    delete globalThis.__uses;
    readsProfiles = !!uses.profile;
    jisr.plugin({
      settings: drawn(), wholeReady: !!def.gatewayBefore?.READY || !!uses.ready, history: !!uses.history,
      ...((def.onBeforeMessageSend || uses.send) && { beforeMessage }), ...((def.onBeforeMessageEdit || uses.send) && { beforeEdit }),
      ...((def.onBeforeRestRequest || uses.requests) && { requests: { "*": (r) => {
        const request = { method: r.method, url: r.path, body: r.body };
        for (const fn of restHooks) if (cancelled(guard(fn, request))) return false;
        r.body = request.body;
      } } }),
      commands: [...ownCommands, ...commandsNow],
      events: {
        ...events,
        ...(uses.presence && {
          PRESENCE_UPDATE: (d) => void (d.user?.id === jisr.state.me()?.id ? (ownStatus = d) : presences.set(d.user?.id, d)),
          READY_SUPPLEMENTAL: (d) => { for (const p of [...(d.merged_presences?.friends ?? []), ...(d.merged_presences?.guilds ?? []).flat()]) presences.set(p.user_id ?? p.user?.id, p); },
          SESSIONS_REPLACE: (d) => { const all = Array.isArray(d) ? d : [], s = all.find((x) => x.session_id === "all") ?? all[0]; if (s) ownStatus = { status: s.status, activities: s.activities ?? [] }; },
        }),
      },
      start: () => def.start?.(),
      stop: () => { guard(() => def.stop?.()); for (const fn of cleanups.splice(0)) guard(fn); },
    });
  };

  globalThis.core = {
    name: "Jisr", OptionType, definePlugin,
    cleanup, icons: ICONS,
    face: ({ color, ...f } = {}) => ({ ...f, tint: color }),
    definePluginSettings: (def, checks) => { options = def; for (const [k, c] of Object.entries(checks ?? {})) Object.assign(def[k], c); return settingsObject(def); },
    Settings: allSettings, PlainSettings: allSettings, SettingsStore,
    migratePluginSettings() {}, migrateSettingFromStorage() {}, migratePluginSetting() {}, migratePluginToSettings() {}, migrateSettingToPlugin() {}, migrateSettingsFromPlugin() {}, migrateOldSettingToNewPlugin() {},
    PluginManager: { plugins: {}, isPluginEnabled: () => false, isPluginRequired: () => false, pluginRequiresRestart: () => false },
    log: { info: console.info, warn: console.warn, error: console.error },
    storage, dataStore: { ...shelf("dataStore"), createStore: (db, s) => shelf(`${db}/${s}`) },
    stores, users: { get: stores.user }, gateway, RestAPI, native, ui, commands,
    notifications: { show: say, openLog() {}, getLog: () => [], delete: () => false, clear() {} },
    messages: {
      onBeforeSend: hook(sendHooks), onBeforeEdit: hook(editHooks), onClick: missing("clicks on messages"), sendBotMessage: botMessage,
      updateMessage(channelId, id, change = {}) { const old = jisr.state.message(id); if (!old) return false; jisr.emit("MESSAGE_UPDATE", { ...old, ...change, id, channel_id: channelId }); if (under.held.size) under.refresh(id); if (beside.held.size) beside.refresh(id); return true; },
    },
    composer: { getDraft: () => "", getDrafts: () => [], insertText: (text) => jisr.write(String(text)), setDraft: (text) => { if (text) jisr.write(String(text)); } },
    badges, notices, userSettings,
    memberListDecorators: { addMemberListDecorator: (id, render, onlyIn) => void memberLines.add(id, render, { onlyIn }), removeMemberListDecorator: (id) => void memberLines.remove(id), refresh: memberLines.refresh },
    SurfaceClasses: { isAvailable: () => false, addSurfacePropsProvider: () => () => {}, notifySurfaceClassesChanged() {}, getSurfaceData: () => ({}) },
    audio: { AudioType: { URL: "url", DATA: "data-uri", BLOB: "blob", PATH: "file-path", DISCORD: "discord", OTHER: "other" }, playAudio: (url, o = {}) => { const p = player(url, o); p.play(); return p; }, createAudioPlayer: (url, o) => player(url, o), identifyAudioType: missing("a player"), addAudioProcessor: missing("changing sounds"), removeAudioProcessor() {}, defaultAudioNames: () => [], audioProcessorFunctions: {} },
    files: { saveJson: async (n, text) => (jisr.save(n, text), true), saveBytes: async (n, bytes) => (jisr.save(n, toBase64(bytes), true), true), pickJson: () => jisr.ask("الصق محتوى ملف JSON"), pickFiles: missing("choosing a file"), zipSync: zip },
    styles: { getQuickCss: missing("styles"), setQuickCss: missing("styles"), listThemes: () => jisr.themes.list(), readTheme: (n) => jisr.themes.read(n), writeTheme: (n, css) => void jisr.themes.write(n, css), deleteTheme: (n) => void jisr.themes.delete(n), register: () => () => {}, unregister: () => false, setEnabled: () => false, list: () => [], onThemeChange: () => () => {} },
    openSettingsTab: () => false, refreshSettingsTab() {}, iconNames: () => [],
  };
})();
