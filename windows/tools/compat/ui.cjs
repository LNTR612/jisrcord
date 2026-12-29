// Stands in for every piece of web interface in a plugin that also does something without one.
const nothing = new Proxy(function () {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => "" : k === "then" || k === Symbol.iterator ? undefined : nothing), apply: () => nothing, construct: () => nothing });
// esbuild copies a module's own names but keeps its prototype, so any name is answered from there
const any = new Proxy({}, { get: (_, k) => (k === "__esModule" ? true : nothing), has: () => true });
module.exports = Object.create(any);
