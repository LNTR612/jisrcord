// What the modules here share. Jisr puts these files together and runs them before the plugin.
const jisr = globalThis.jisr, core = globalThis.core;
const once = new Set();
/** For what Jisr can't do: says so in the log, once. */
const lacks = (what) => (...args) => { if (!once.has(what)) (once.add(what), console.warn(`${what} has no match in Jisr, so it does nothing`)); return args[0]; };
const some = (fn, ...args) => { try { return fn(...args); } catch (err) { console.error(err); } };
