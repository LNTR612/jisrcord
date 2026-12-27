import { settingsOf } from "./runtime.js";
const store = new Proxy({}, { get: (_, k) => jisr.settings[k], set: (_, k, v) => ((jisr.settings[k] = v), true), has: (_, k) => k in jisr.settings, ownKeys: () => Reflect.ownKeys(jisr.settings), getOwnPropertyDescriptor: () => ({ enumerable: true, configurable: true }) });
export function definePluginSettings(def) {
  const s = { def, store, plain: store, pluginName: "", use: () => store, withPrivateSettings: () => s };
  settingsOf.current ??= s;
  return s;
}
export const Settings = { plugins: new Proxy({}, { get: () => store }) };
