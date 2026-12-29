// Which plugins there are and which are on. Only reads: the user turns them on and off.
{
  const plugin = (id) => jisr.plugins().find((p) => p.id === id || p.name === id);
  const never = (what) => () => { console.warn(`${what}: only the user turns plugins on and off`); return false; };
  api.PluginManager = { isPluginEnabled: (id) => !!plugin(id)?.on, isPluginRequired: () => false, pluginRequiresRestart: () => false, isSettingHidden: () => false, isSettingDisabled: () => false, hasAnyVisibleSettings: () => true, startPlugin: never("PluginManager.startPlugin"), stopPlugin: never("PluginManager.stopPlugin"), get plugins() { return Object.fromEntries(jisr.plugins().map((p) => [p.name, p])); } };
}
