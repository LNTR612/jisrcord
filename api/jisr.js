// Runs first in every plugin's own context. `__host` is taken away before the plugin's code runs.
(() => {
  const host = globalThis.__host;
  delete globalThis.__host;
  const call = (op, ...args) => {
    const out = host(op, JSON.stringify(args));
    return out === undefined ? undefined : JSON.parse(out);
  };

  // Code that is not in the plugin's file runs only once the user allowed it. `script` throws until then
  for (const some of [function () {}, async function () {}, function* () {}, async function* () {}]) {
    const kind = Object.getPrototypeOf(some), real = kind.constructor;
    const asks = function (...code) { host("script", "[]"); return real(...code); };
    Object.defineProperty(asks, "prototype", { value: kind });
    Object.defineProperty(kind, "constructor", { value: asks, writable: false, configurable: false });
    if (real === globalThis.Function) Object.defineProperty(globalThis, "Function", { value: asks });
  }
  const run = globalThis.eval;
  Object.defineProperty(globalThis, "eval", { value: (code) => { if (typeof code !== "string") return code; host("script", "[]"); return run(code); }, writable: false, configurable: false });

  let nextId = 1;
  const waiting = new Map(); // id -> { resolve, reject } or a timer callback
  const later = (op, ...args) =>
    new Promise((resolve, reject) => {
      const id = nextId++;
      waiting.set(id, { resolve, reject });
      try {
        call(op, id, ...args);
      } catch (err) {
        waiting.delete(id);
        reject(err);
      }
    });

  const show = (v) => {
    if (typeof v === "string") return v;
    if (v instanceof Error) return `${v}\n${v.stack ?? ""}`;
    try {
      return JSON.stringify(v) ?? String(v);
    } catch {
      return String(v);
    }
  };
  const log = (level) => (...parts) => call("log", level, parts.map(show).join(" "));
  globalThis.console = { log: log("info"), info: log("info"), debug: log("info"), warn: log("warn"), error: log("error") };

  const timer = (repeat) => (fn, ms = 0, ...args) => {
    const id = nextId++;
    const wait = Math.max(repeat ? 10 : 0, Number(ms) || 0);
    waiting.set(id, () => {
      if (repeat) call("timer", id, wait);
      else waiting.delete(id);
      fn(...args);
    });
    call("timer", id, wait);
    return id;
  };
  globalThis.setTimeout = timer(false);
  globalThis.setInterval = timer(true);
  globalThis.clearTimeout = globalThis.clearInterval = (id) => void waiting.delete(id);
  globalThis.queueMicrotask ??= (fn) => void Promise.resolve().then(fn);

  // Enough of URL for reading and editing web addresses
  const unplus = (s) => { try { return decodeURIComponent(s.replace(/\+/g, " ")); } catch { return s; } };
  const plus = (s) => encodeURIComponent(s).replace(/%20/g, "+").replace(/[!'()~]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  globalThis.URLSearchParams ??= class URLSearchParams {
    #list = [];
    #changed;
    constructor(from = "", changed) {
      if (typeof from === "string") this.#list = from.replace(/^\?/, "").split("&").filter(Boolean).map((p) => { const i = p.indexOf("="); return i < 0 ? [unplus(p), ""] : [unplus(p.slice(0, i)), unplus(p.slice(i + 1))]; });
      else this.#list = [...(from[Symbol.iterator] ? from : Object.entries(from))].map(([k, v]) => [String(k), String(v)]);
      this.#changed = changed;
    }
    get(k) { return this.#list.find((p) => p[0] === k)?.[1] ?? null; }
    getAll(k) { return this.#list.filter((p) => p[0] === k).map((p) => p[1]); }
    has(k) { return this.#list.some((p) => p[0] === k); }
    append(k, v) { this.#list.push([String(k), String(v)]); this.#changed?.(); }
    delete(k) { this.#list = this.#list.filter((p) => p[0] !== k); this.#changed?.(); }
    set(k, v) { const p = this.#list.find((p) => p[0] === k); if (!p) return this.append(k, v); p[1] = String(v); this.#list = this.#list.filter((q) => q === p || q[0] !== k); this.#changed?.(); }
    forEach(fn) { for (const [k, v] of [...this.#list]) fn(v, k, this); }
    keys() { return this.#list.map((p) => p[0])[Symbol.iterator](); }
    values() { return this.#list.map((p) => p[1])[Symbol.iterator](); }
    entries() { return this.#list.map((p) => [...p])[Symbol.iterator](); }
    [Symbol.iterator]() { return this.entries(); }
    get size() { return this.#list.length; }
    toString() { return this.#list.map(([k, v]) => `${plus(k)}=${plus(v)}`).join("&"); }
  };
  globalThis.URL ??= class URL {
    constructor(url, base) {
      let m = /^([a-z][a-z0-9+.-]*:)\/\/(?:([^/?#@]*)@)?(\[[^\]]*\]|[^/?#:]*)(?::(\d*))?([^?#]*)(\?[^#]*)?(#.*)?$/i.exec(String(url).trim());
      if (!m && base) { const b = new URL(base), u = String(url); return new URL(u.startsWith("/") ? b.origin + u : b.origin + b.pathname.replace(/[^/]*$/, "") + u); }
      if (!m) throw new TypeError(`Invalid URL: ${url}`);
      this.protocol = m[1].toLowerCase();
      [this.username = "", this.password = ""] = (m[2] ?? "").split(":");
      this.hostname = m[3].toLowerCase();
      this.port = m[4] === { "http:": "80", "https:": "443" }[this.protocol] ? "" : m[4] ?? "";
      this.pathname = m[5] || "/";
      this.hash = m[7] === "#" ? "" : m[7] ?? "";
      this.search = m[6] ?? "";
    }
    #search = "";
    get search() { return this.#search; }
    set search(v) { v = String(v).replace(/^\?/, ""); this.#search = v && "?" + v; this.searchParams = new URLSearchParams(v, () => { const s = this.searchParams.toString(); this.#search = s && "?" + s; }); }
    get host() { return this.hostname + (this.port && ":" + this.port); }
    get origin() { return `${this.protocol}//${this.host}`; }
    get href() { return `${this.protocol}//${this.username && this.username + (this.password && ":" + this.password) + "@"}${this.host}${this.pathname}${this.search}${this.hash}`; }
    toString() { return this.href; }
    toJSON() { return this.href; }
  };

  // What a `/` command's options can be, as Discord numbers them
  const OPTIONS = { text: 3, integer: 4, boolean: 5, user: 6, channel: 7, role: 8, mentionable: 9, number: 10 };
  let plugin = null;
  // What it draws at a message, a name over messages, or a member in a list
  // Other names the settings page's kinds go by
  const KINDS = { boolean: "switch", string: "text", bigint: "text" };
  const drawers = { message: new Set(), name: new Set(), member: new Set() };
  const drawnPresses = new Map(); // what a press on a drawn button runs
  const windows = new Map(); // number -> what is told of presses in it
  let shownWindows = 0;
  const extra = { events: {}, send: {} };
  const listen = (table, name, fn) => {
    (table[name] ??= []).push(fn);
    if (plugin) subscribe();
    return () => {
      table[name] = table[name].filter((f) => f !== fn);
    };
  };
  const guard = (fn, ...args) => {
    try {
      const out = fn(...args);
      out?.catch?.((err) => console.error(err ?? "stopped for taking too long"));
      return out;
    } catch (err) {
      console.error(err ?? "stopped for taking too long");
    }
  };
  const subscribe = () =>
    call("register", {
      // In the order the plugin wrote them
      settings: Object.fromEntries(Object.entries(plugin.settings ?? {}).map(([key, spec], at) => [key, { ...spec, type: KINDS[spec.type] ?? spec.type, title: spec.title ?? spec.name, at }])),
      draws: Object.keys(drawers).filter((kind) => drawers[kind].size),
      events: [...new Set([...Object.keys(plugin.events ?? {}), ...Object.keys(extra.events)])],
      send: [...new Set([...Object.keys(plugin.send ?? {}), ...Object.keys(extra.send)])].map(Number),
      requests: Object.keys(plugin.requests ?? {}),
      message: !!plugin.beforeMessage,
      edit: !!plugin.beforeEdit,
      ready: !!plugin.wholeReady,
      history: !!plugin.history,
      commands: (plugin.commands ?? []).filter((c) => !c.slash).map(({ name, description = "" }) => ({ name, description })),
      slash: (plugin.commands ?? []).filter((c) => c.slash).map(({ name, description = "", options = [] }) => ({ name, description, options: options.map(({ name, description = "", type = 3, required, choices }) => ({ name, description, type: OPTIONS[type] ?? type, required: !!required, choices })) })),
      buttons: faces(),
    });

  // A button's text, icon and state may each be a function, read again on every draw
  const PLACES = ["account", "servers", "titlebar", "composer", "message-bar", "members", "channel-menu", "server-menu", "message-menu", "user-menu", "card", "profile", "voice-people"];
  const read = (v) => (typeof v === "function" ? guard(v) : v);
  const ids = (list) => (read(list) ?? []).slice(0, 100).map(String).sort(); // whose row it is in, and where it is on
  const besides = (b) => { const who = ids(b.people); return { people: who, on: ids(b.on), right: !!read(b.right), each: b.each ? Object.fromEntries(who.map((id) => { const { label, icon, off } = guard(b.each, id) ?? {}; return [id, { label: label == null ? null : String(label), icon: icon ?? null, off: !!off }]; })) : {} }; };
  const face = (b) => ({ id: b.id, place: b.place, label: String(read(b.label) ?? b.id), icon: read(b.icon) ?? null, color: read(b.color) ?? null, under: String(read(b.under) ?? ""), image: read(b.image) ?? null, active: !!read(b.active), danger: !!b.danger, ...(b.place === "voice-people" && besides(b)), options: !!b.options, ask: b.place !== "card" && b.place !== "profile" && (!!b.visible || !!b.rows), items: (read(b.items) ?? []).map((i) => ({ id: String(i.id), label: String(read(i.label) ?? i.id), icon: read(i.icon) ?? null, image: read(i.image) ?? null, danger: !!i.danger })) });
  let buttons = [];
  let pages = 0;
  const inPages = new Map(); // the buttons on the pages the plugin opened last
  // A card shows only while its `visible` says so
  const faces = () => buttons.filter((b) => b.place !== "card" || read(b.visible ?? true)).map(face);
  const redraw = () => plugin && call("buttons", faces());
  const addButton = (b) => {
    if (!PLACES.includes(b?.place)) throw new Error(`a button's place is one of: ${PLACES.join(", ")}`);
    if (typeof b.onPress !== "function" && !b.items && !b.rows && b.place !== "card") throw new Error("a button needs onPress");
    const button = { ...b, id: String(b.id ?? `button-${buttons.length + 1}`) };
    if (buttons.some((x) => x.id === button.id)) throw new Error(`two buttons are called ${button.id}`);
    buttons.push(button);
    redraw();
    return {
      update: (change = {}) => (Object.assign(button, change, { id: button.id, place: button.place }), redraw()),
      remove: () => ((buttons = buttons.filter((x) => x !== button)), redraw()),
    };
  };

  const settings = new Proxy({}, {
    get: (_, key) => (typeof key === "string" ? call("setting", key) ?? plugin?.settings?.[key]?.default : undefined),
    set: (_, key, value) => (call("setSetting", key, value ?? null), redraw(), true),
    has: (_, key) => key in (plugin?.settings ?? {}),
    ownKeys: () => Reflect.ownKeys(plugin?.settings ?? {}),
    getOwnPropertyDescriptor: () => ({ enumerable: true, configurable: true }),
  });

  // What a button's onPress answers shows as a notification, which has no mentions or times of its own
  const tell = (out) => void (typeof out === "string" && out && jisr.toast(plain(out)));
  const plain = (text) => String(text)
    .replace(/<@!?(\d+)>/g, (_, id) => { const u = call("state", "user", id); return u?.global_name || u?.username || id; })
    .replace(/<#(\d+)>/g, (_, id) => "#" + (call("state", "channel", id)?.name ?? id))
    .replace(/<t:(\d+)(?::\w)?>/g, (_, at) => { const s = Math.round(Date.now() / 1000 - at), a = Math.abs(s), t = a < 60 ? `${a}s` : a < 3600 ? `${Math.round(a / 60)}m` : a < 86400 ? `${Math.round(a / 3600)}h` : `${Math.round(a / 86400)}d`; return s < 0 ? `in ${t}` : `${t} ago`; })
    .replace(/\*\*|`/g, "");
  const response = (r) => ({ ...r, json: () => JSON.parse(r.text) });
  const rest = async (method, path, body) => response(await later("rest", method, path, body ?? null));
  let loading = null;
  // Jisr keeps the answer by itself, and what changes after it
  const loadSettings = async () => {
    if (!call("state", "settings", "")) {
      const res = await (loading ??= rest("GET", "/users/@me/settings-proto/1").finally(() => (loading = null)));
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
    }
    return call("state", "settings", "");
  };

  globalThis.jisr = Object.freeze({
    plugin(def) {
      if (plugin) throw new Error("jisr.plugin was called twice");
      for (const b of def.buttons ?? []) addButton(b);
      plugin = def;
      subscribe();
    },
    settings,
    storage: Object.freeze({ get: (key) => call("storageGet", key), set: (key, value) => call("storageSet", key, value ?? null) }),
    state: Object.freeze({
      me: () => call("state", "me", ""),
      session: () => call("state", "session", ""),
      user: (id) => call("state", "user", id),
      guild: (id) => call("state", "guild", id),
      guilds: () => call("state", "guilds", ""),
      channel: (id) => call("state", "channel", id),
      /** The channel whose messages Phoenix loaded last. */
      active: () => call("state", "active", ""),
      /** The account's own settings: base64 of a protobuf. */
      settings: () => call("state", "settings", ""),
      /** The same, asked of Discord when it signed in without them. Needs `rest`. */
      loadSettings,
      /** What is muted, per server, as it was at sign-in. */
      guildSettings: () => call("state", "guildSettings", ""),
      /** { all, mine }: a server's roles, and the ids of yours. */
      roles: (guild) => call("state", "roles", guild),
      channels: (guild = "") => call("state", "channels", guild),
      /** Whether you can see a channel. What Jisr does not know counts as seen. */
      sees: (id) => call("state", "sees", id),
      /** Messages seen lately. Only with `history: true` in the plugin. */
      message: (id) => call("state", "message", id),
      messages: (channel) => call("state", "messages", channel),
      dms: () => call("state", "dms", ""),
      lastMessages: () => call("state", "lastMessages", ""),
      unread: () => call("state", "unread", ""),
      /** Server -> its unread channels, without direct messages. */
      unreadServers: () => call("state", "unreadServers", ""),
      voice: (id) => call("state", "voice", id),
      voiceIn: (channel) => call("state", "voiceIn", channel),
      voiceInGuild: (guild) => call("state", "voiceInGuild", guild),
      relationship: (id) => call("state", "relationship", id),
      relationships: () => call("state", "relationships", ""),
      /** When you became friends, or null. */
      friendSince: (id) => call("state", "friendSince", id),
      /** A friend's { status, client_status, activities }, or null. */
      presence: (id) => call("state", "presence", id),
    }),
    on: (event, fn) => listen(extra.events, event, fn),
    onSend: (op, fn) => listen(extra.send, String(op), fn),
    /** Hands Phoenix a gateway event only it sees. */
    emit: (event, data) => call("emit", event, data),
    /** Leaves a deleted message in its channel, with these words, also when Phoenix loads the channel again. Needs `history: true`. Without an id, forgets all. */
    keepMessage: (id = "", content = "") => call("keepMessage", String(id), String(content)),
    forgetMessage: (id) => call("forgetMessage", String(id)),
    /** Sends a gateway command to Discord. */
    send: (op, data) => call("send", op, data),
    rest: Object.freeze({
      get: (path) => rest("GET", path),
      post: (path, body) => rest("POST", path, body),
      put: (path, body) => rest("PUT", path, body),
      patch: (path, body) => rest("PATCH", path, body),
      delete: (path) => rest("DELETE", path),
    }),
    fetch: async (url, options = {}) =>
      response(await later("fetch", String(url), { method: options.method ?? "GET", headers: options.headers ?? {}, body: options.body ?? null, base64: !!options.base64, ...(options.account && { account: String(options.account) }) })),
    /** An SQLite database of the plugin's own, with the `db` permission. All answer later. */
    db: Object.freeze({
      /** The rows, as objects: all("SELECT * FROM t WHERE id = ?", [id]). */
      all: (sql, params = []) => later("db", "all", String(sql), params),
      /** Changes something. Answers { changes, id }. */
      run: (sql, params = []) => later("db", "run", String(sql), params),
      /** Several statements split by `;`. All of them count, or none. */
      exec: (sql) => later("db", "exec", String(sql), []),
    }),
    /** The user's account on a website Jisr knows. `fetch(url, { account })` acts with it, and the plugin never sees it. */
    account: Object.freeze({ signedIn: (site) => call("signedIn", String(site)), accepts: (site) => later("accepts", String(site)), link: (site) => later("link", String(site)), signIn: (site, words) => later("signIn", String(site), String(words)), signOut: (site) => call("signOut", String(site)) }),
    /** "linux" or "windows". A plugin has to work on both, so only words that differ should ask. */
    os: call("os"),
    /** The icons and pictures Jisr has. There are no others: a plugin can't bring its own. */
    assets: Object.freeze({
      /** For a button's `icon`: one of Discord's own by name, or one of Jisr's. */
      icon: (name) => call("assets", "icon", String(name)),
      /** A picture's address. */
      image: (name) => call("assets", "image", String(name)),
      /** { icons, images }: every name there is. */
      list: () => call("assets", "list"),
    }),
    /** [{ id, name, version, on }] of all plugins. */
    plugins: () => call("plugins"),
    /** The user's themes, with the `themes` permission. What a plugin writes is `<its id>-<name>`, and it changes no other. */
    themes: Object.freeze({ list: () => call("themes", "list"), read: (name) => call("themes", "read", String(name)), write: (name, css) => call("themes", "write", String(name), String(css)), delete: (name) => call("themes", "delete", String(name)) }),
    /** Whether Discord is in Arabic. */
    arabic: () => call("arabic"),
    /** "mute" or "deafen": presses your own button for it, on or off. Only after the user pressed something. */
    selfVoice: (what) => call("selfVoice", String(what)),
    /** { valid, timeZone, offsetSeconds, abbreviation } of a time zone like "Asia/Riyadh", or of this computer. */
    timeZone: (zone = "", ms = Date.now()) => call("timeZone", String(zone), ms),
    sleep: (ms) => new Promise((done) => setTimeout(done, ms)),
    /** Shows a message in the channel that only you see. */
    reply: (channel, content) => call("reply", channel, String(content)),
    toast: (text) => call("toast", String(text)),
    /** Text for a notification or a page: names instead of <@id> and <#id>, and times instead of <t:…>. */
    plain,
    /** Copies text. Only after the user pressed or ran something. */
    copy: (text) => call("copy", String(text)),
    /** Presses Discord's own Mark As Read on each of these servers. Only after the user pressed something. */
    markRead: (servers) => call("markRead", servers.map(String)),
    /** Writes text in the open channel's message box, for the user to send or change. Same rule. */
    write: (text) => call("write", String(text)),
    /** Writes a file to the downloads folder. Same rule. */
    save: (name, data, base64 = false) => call("save", String(name), String(data), !!base64),
    /** Plays a sound from the web, volume 0 to 100. */
    play: (url, volume = 100) => call("play", String(url), volume),
    /** Colours Discord with CSS variables like --bg-primary and --accent. "" gives Discord's own back. */
    theme: (css) => call("theme", String(css)),
    /** Tells the library in the plugin's `// @native` line: { call, arg, css, status }. */
    native: (say) => call("native", say),
    /** Says it out loud, rate -100 to 100. */
    speak: (text, rate = 0) => call("speak", String(text), String(Math.round(rate))),
    /** Opens an https link, or discord://-/channels/… and /users/… in this Discord. Same rule. */
    open: (url) => call("open", String(url)),
    /**
     * Opens a page over Discord: a title, and parts of { title, text, buttons: [{ label, danger, onPress }] }.
     * A part with an `image` is a row about somebody: { image, user, title, tag, icons, note, text, bright, score, vote, onUp, onDown, onRemove }.
     * With `time` too it is a line of a log: { image, user, time, since, mark: { icon, color }, title, text, actions: [{ icon, onPress }] }, and { line: "MON" } is a line across.
     * `button: { label, onPress }` is under all parts. `write: { hint, onSend }` puts a text box at the bottom, or with `onPress` in place of `onSend` a box to press.
     * With `key`, and `update` too, the page of that key changes where it is, and none opens when it was closed.
     */
    page(title, parts, { key = "", update = false, write, button } = {}) {
      const at = ++pages;
      for (const key of inPages.keys()) if (Number(key.split(":")[1]) < at - 1) inPages.delete(key);
      const drawn = (list, i) => (list ?? []).map((b, n) => (inPages.set(`page:${at}:${i}:${n}`, b.onPress), { id: `page:${at}:${i}:${n}`, label: String(b.label), danger: !!b.danger }));
      const press = (fn, i, n) => (typeof fn === "function" ? (inPages.set(`page:${at}:${i}:${n}`, fn), `page:${at}:${i}:${n}`) : null);
      const logged = (p, i) => (p.time ? { time: String(p.time), since: String(p.since ?? ""), mark: p.mark ? { icon: String(p.mark.icon), color: p.mark.color ?? null } : null, actions: (p.actions ?? []).map((a, n) => ({ icon: String(a.icon), id: press(a.onPress, i, `do${n}`) })) } : {});
      const about = (p, i) => (p.line ? { line: true } : p.image ? { ...logged(p, i), image: String(p.image), user: p.user ?? null, tag: p.tag ?? null, icons: p.icons ?? [], note: String(p.note ?? ""), bright: !!p.bright, score: p.score ?? null, vote: Math.sign(p.vote ?? 0), up: press(p.onUp, i, "up"), down: press(p.onDown, i, "down"), remove: press(p.onRemove, i, "remove") } : {});
      const list = [].concat(parts ?? []).map((p, i) => (typeof p === "string" ? { text: p } : { title: p.line ? String(p.line) : p.title == null ? null : String(p.title), text: String(p.text ?? ""), buttons: drawn(p.buttons, i), ...about(p, i) }));
      call("page", String(title), list, { key: String(key), update: !!update, write: write ? { hint: String(write.hint ?? ""), locked: !write.onSend, id: press(write.onSend ?? write.onPress, "write", 0) } : null, button: button ? { label: String(button.label), id: press(button.onPress, "button", 0) } : null });
    },
    /**
     * Opens a window drawn from a tree of nodes: { title, size, body, footer }.
     * `onAction(action, value)` hears its controls. Answers { update(changes), close() }.
     */
    window({ onAction, onClose, ...spec }) {
      const id = ++shownWindows;
      let look = spec, open = true;
      windows.set(id, (action, value) => {
        if (action !== "\u0001close") return onAction?.(action, value);
        open = false;
        windows.delete(id);
        return onClose?.();
      });
      const send = (update) => call("show", { window: { ...look, id, update } });
      send(false);
      return Object.freeze({
        id,
        update: (next = {}) => (open && ((look = { ...look, ...next }), send(true)), open),
        close: () => { if (!open) return false; call("show", { close: { id } }); return true; },
      });
    },
    /** A notification with a button, which stays until it is answered: { text, button, onPress }. Answers a function that takes it away. */
    notice({ text, button = "", color = "", onPress }) {
      const id = ++shownWindows;
      windows.set(id, (action) => (windows.delete(id), action === "press" ? onPress?.() : undefined));
      call("show", { notice: { id, text: String(text), button: String(button), color: String(color) } });
      return () => windows.delete(id) && (call("show", { close: { id } }), true);
    },
    /** Draws at every `message`, `name` or `member`: fn(id) answers pieces of { text, color, icon, tint, row, markup }. One at a member can have a button that shows while the pointer is on the row: `button` (an icon), `tip` and `onPress`. `keep: true` at a message leaves it there when the user deletes it. */
    draw(kind, fn) {
      if (!drawers[kind]) throw new Error(`draws at one of: ${Object.keys(drawers).join(", ")}`);
      drawers[kind].add(fn);
      if (plugin) subscribe();
      return () => (drawers[kind].delete(fn), plugin && subscribe());
    },
    /** The plugin's commands from now on. */
    recommand: (commands) => { if (plugin) (plugin = { ...plugin, commands }, subscribe()); },
    /** Asks what is drawn at one id again, or at all of them. */
    refresh: (kind, id = null) => call("show", { redraw: kind, id: id == null ? null : String(id) }),
    /** Asks the user to write a line of text. Answers it, or null when they didn't. Only after they pressed something. */
    ask: (title, initial = "") => later("ask", String(title), String(initial)),
    /** Draws a button in Discord. Returns { update(changes), remove() }. */
    button: addButton,
    /** Draws the plugin's buttons again, after what their functions answer changed. */
    redraw,
  });
  // Without the permission Discord's own requests are out of reach here too, so the two names mean one thing
  globalThis.fetch = jisr.fetch;

  // Each stage gets what the one before left. undefined keeps it, false drops it, an object replaces it.
  const chain = (fns, value, name) => {
    let changed = false;
    // Megabytes. Who changes something in these returns it, so they are not compared
    const big = name === "READY" || name === "READY_SUPPLEMENTAL";
    for (const fn of fns) {
      if (!fn) continue;
      const before = big ? "" : JSON.stringify(value);
      const out = guard(fn, value);
      if (out === false) return "false";
      const answered = out && typeof out === "object" && typeof out.then !== "function";
      if (answered) value = out;
      if (big ? answered : JSON.stringify(value) !== before) changed = true;
    }
    return changed ? JSON.stringify(value) : undefined;
  };

  const stages = {
    event: (name, data) => chain([plugin.events?.[name], ...(extra.events[name] ?? [])], data, name),
    send: (op, data) => chain([plugin.send?.[op], ...(extra.send[op] ?? [])], data),
    message: (_, data) => chain([plugin.beforeMessage], data),
    edit: (_, data) => chain([plugin.beforeEdit], data),
    request: (pattern, data) => chain([plugin.requests?.[pattern]], data),
    command(name, { args, channel }) {
      const command = plugin.commands.find((c) => c.name === name);
      Promise.resolve()
        .then(() => command.run(args, { channel, args: args.split(/\s+/).filter(Boolean) }))
        .then((out) => out != null && out !== "" && jisr.reply(channel, out))
        .catch((err) => (console.error(err), jisr.reply(channel, `⚠️ ${name}: ${err?.message ?? err}`)));
    },
    // Discord's own `/` list. A text answers the user alone, and { send } goes to the channel
    slash(name, { at, args, channel }) {
      const command = plugin.commands.find((c) => c.slash && c.name === name), done = (send) => call("shown", at, { send });
      Promise.resolve()
        .then(() => command.run(Object.fromEntries(args.map((a) => [a.name, a.value])), { channel, args }))
        .then((out) => { if (typeof out === "string" && out) jisr.reply(channel, out); done(out?.send ? String(out.send) : null); })
        .catch((err) => (console.error(err), jisr.reply(channel, `⚠️ /${name}: ${err?.message ?? err}`), done(null)));
    },
    setting: (key, value) => {
      const spec = plugin.settings?.[key];
      guard((spec?.type === "button" ? spec.onPress : spec?.onChange) ?? (() => {}), value);
      redraw();
    },
    // In a menu, `target` is what was right-clicked: { channel }, { server }, { user } or { message, channel }
    // `rows(target)` answers the row as it is for that one thing, { label, items }, or nothing
    visible: (id, target) => {
      const button = buttons.find((b) => b.id === id);
      if (button?.rows) {
        const row = guard(button.rows, target);
        return row ? JSON.stringify({ label: String(row.label ?? id), danger: !!row.danger, items: (row.items ?? []).map((i) => ({ id: String(i.id), label: String(i.label), danger: !!i.danger })) }) : "false";
      }
      return stages.asks(id, target);
    },
    asks: (id, target) => String(!!guard(buttons.find((b) => b.id === id)?.visible ?? (() => true), target)),
    draw(kind, id) {
      const out = [...drawers[kind]].flatMap((fn) => guard(fn, id) ?? []).filter((piece) => piece && (piece.text || piece.icon || piece.tint || piece.row || piece.keep)).map((piece, at) => {
        if (typeof piece.onPress !== "function" || !piece.button) return piece;
        const press = `draw:${kind}:${id}:${at}`;
        drawnPresses.delete(press);
        if (drawnPresses.size > 3000) drawnPresses.delete(drawnPresses.keys().next().value);
        drawnPresses.set(press, piece.onPress);
        return { ...piece, press };
      });
      return out.length ? JSON.stringify(out) : undefined;
    },
    press(id, data) {
      if (id.startsWith("window:")) {
        const { action, value } = JSON.parse(data?.item ?? "{}");
        return void guard(windows.get(Number(id.slice(7))) ?? (() => {}), action, value ?? undefined);
      }
      if (id.startsWith("draw:")) return void Promise.resolve(guard(drawnPresses.get(id) ?? (() => {}))).then(tell);
      if (id.startsWith("page:")) return void Promise.resolve(guard(inPages.get(id) ?? (() => {}), data?.item)).then((out) => (tell(out), redraw()), redraw);
      const button = buttons.find((b) => b.id === id);
      const run = button?.rows ? (target) => button.onPress(target, data?.item) : data?.item ? read(button?.items)?.find((i) => String(i.id) === data.item)?.onPress : button?.onPress;
      if (!run) return;
      Promise.resolve(guard(run, data?.target)).then((out) => (tell(out), redraw()), redraw);
      redraw();
    },
    // What a button in the `profile` place shows for { user }: { label, images, more }, or nothing. It may take its time
    profile(id, { at, target }) {
      const b = buttons.find((b) => b.id === id);
      Promise.resolve(guard(b?.show ?? (() => null), target)).catch(() => null).then((out) => call("shown", at, out ? { label: String(out.label ?? read(b.label) ?? id), images: [].concat(out.images ?? []).map(String), more: Math.max(0, out.more | 0) } : null));
    },
    start: () => void guard(() => plugin.start?.()),
    stop: () => void guard(() => plugin.stop?.()),
    done(_, { id, ok, value }) {
      const entry = waiting.get(id);
      if (typeof entry === "function") return void guard(entry);
      waiting.delete(id);
      if (ok) entry?.resolve(value);
      else entry?.reject(new Error(value));
    },
  };
  Object.defineProperty(globalThis, "__dispatch", {
    value: (stage, name, data) => (plugin ? stages[stage](name, data === "" ? undefined : JSON.parse(data)) : undefined),
  });
})();
