const names = new Proxy({}, { get: (_, name) => ({ name: String(name), id: 0n }) });
export const Devs = names;
export const EquicordDevs = names;
