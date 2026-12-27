// Runs first in every plugin's own context. `__host` is taken away before the plugin's code runs.
(() => {
  const host = globalThis.__host;
  delete globalThis.__host;
  const call = (op, ...args) => {
    const out = host(op, JSON.stringify(args));
    return out === undefined ? undefined : JSON.parse(out);
  };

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

  let plugin = null;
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
      out?.catch?.((err) => console.error(err));
      return out;
    } catch (err) {
      console.error(err);
    }
  };
  const subscribe = () =>
    call("register", {
      settings: plugin.settings ?? {},
      events: [...new Set([...Object.keys(plugin.events ?? {}), ...Object.keys(extra.events)])],
      send: [...new Set([...Object.keys(plugin.send ?? {}), ...Object.keys(extra.send)])].map(Number),
      requests: Object.keys(plugin.requests ?? {}),
      message: !!plugin.beforeMessage,
      edit: !!plugin.beforeEdit,
      commands: (plugin.commands ?? []).map(({ name, description = "" }) => ({ name, description })),
      buttons: buttons.map(face),
    });

  // A button's text, icon and state may each be a function, read again on every draw
  const PLACES = ["account", "servers", "titlebar"];
  const read = (v) => (typeof v === "function" ? guard(v) : v);
  const face = (b) => ({ id: b.id, place: b.place, label: String(read(b.label) ?? b.id), icon: read(b.icon) ?? null, active: !!read(b.active), danger: !!b.danger, options: !!b.options });
  let buttons = [];
  const redraw = () => plugin && call("buttons", buttons.map(face));
  const addButton = (b) => {
    if (!PLACES.includes(b?.place)) throw new Error(`a button's place is one of: ${PLACES.join(", ")}`);
    if (typeof b.onPress !== "function") throw new Error("a button needs onPress");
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

  const response = (r) => ({ ...r, json: () => JSON.parse(r.text) });
  const rest = async (method, path, body) => response(await later("rest", method, path, body ?? null));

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
      voice: (id) => call("state", "voice", id),
      voiceIn: (channel) => call("state", "voiceIn", channel),
      voiceInGuild: (guild) => call("state", "voiceInGuild", guild),
      relationship: (id) => call("state", "relationship", id),
      relationships: () => call("state", "relationships", ""),
    }),
    on: (event, fn) => listen(extra.events, event, fn),
    onSend: (op, fn) => listen(extra.send, String(op), fn),
    /** Hands Phoenix a gateway event only it sees. */
    emit: (event, data) => call("emit", event, data),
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
      response(await later("fetch", String(url), { method: options.method ?? "GET", headers: options.headers ?? {}, body: options.body ?? null })),
    sleep: (ms) => new Promise((done) => setTimeout(done, ms)),
    /** Shows a message in the channel that only you see. */
    reply: (channel, content) => call("reply", channel, String(content)),
    toast: (text) => call("toast", String(text)),
    /** Opens a page over Discord: a title, and parts of { title, text }. */
    page: (title, parts) => call("page", String(title), [].concat(parts ?? []).map((p) => (typeof p === "string" ? { text: p } : { title: p.title == null ? null : String(p.title), text: String(p.text ?? "") }))),
    /** Draws a button in Discord. Returns { update(changes), remove() }. */
    button: addButton,
    /** Draws the plugin's buttons again, after what their functions answer changed. */
    redraw,
  });
  // Without the permission Discord's own requests are out of reach here too, so the two names mean one thing
  globalThis.fetch = jisr.fetch;

  // Each stage gets what the one before left. undefined keeps it, false drops it, an object replaces it.
  const chain = (fns, value, ...rest) => {
    let changed = false;
    for (const fn of fns) {
      if (!fn) continue;
      const before = JSON.stringify(value);
      const out = guard(fn, value, ...rest);
      if (out === false) return "false";
      if (out && typeof out === "object" && typeof out.then !== "function") value = out;
      if (JSON.stringify(value) !== before) changed = true;
    }
    return changed ? JSON.stringify(value) : undefined;
  };

  const stages = {
    event: (name, data) => chain([plugin.events?.[name], ...(extra.events[name] ?? [])], data),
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
    setting: (key, value) => {
      guard(plugin.settings?.[key]?.onChange ?? (() => {}), value);
      redraw();
    },
    press(id) {
      const button = buttons.find((b) => b.id === id);
      if (!button) return;
      Promise.resolve(guard(button.onPress)).then(redraw, redraw);
      redraw();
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
