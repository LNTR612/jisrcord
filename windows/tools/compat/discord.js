import { channel, send, user } from "./runtime.js";
export const sendMessage = (id, data, _wait, options = {}) => send(id, data.content, options.messageReference ? { message_reference: options.messageReference } : {});
export const getUniqueUsername = (u) => u.username;
export const fetchUserProfile = async (id) => { const r = await jisr.rest.get(`/users/${id}/profile`); if (!r.ok) throw new Error(`HTTP ${r.status}`); return r.json(); };
export const openPrivateChannel = async (id) => { const r = await jisr.rest.post("/users/@me/channels", { recipients: [id] }); return r.json().id; };
export { channel, user };
// Phoenix doesn't say which channel is open
export const getCurrentChannel = () => undefined;
export const getCurrentGuild = () => undefined;
