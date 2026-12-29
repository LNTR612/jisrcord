// Does nothing: the user's settings stay on this computer.
api.SettingsSync = new Proxy({}, { get: (_, name) => (typeof name === "string" ? lacks(`SettingsSync.${name}`) : undefined) });
