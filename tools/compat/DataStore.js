export const createStore = () => undefined;
export const get = async (key) => jisr.storage.get(key) ?? undefined;
export const set = async (key, value) => jisr.storage.set(key, value);
export const update = async (key, fn) => jisr.storage.set(key, fn(jisr.storage.get(key) ?? undefined));
export const del = async (key) => jisr.storage.set(key, null);
