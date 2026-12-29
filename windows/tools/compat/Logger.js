export class Logger { constructor(name) { this.name = name; } }
for (const level of ["log", "info", "warn", "error", "debug"]) Logger.prototype[level] = (...a) => console[level](...a);
export default Logger;
