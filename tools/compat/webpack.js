import { FluxDispatcher, channel, guild, send, user, voice } from "./runtime.js";
export { FluxDispatcher };
const byId = (list, key) => Object.fromEntries(list.map((v) => [v[key], v]));
export const UserStore = { getCurrentUser: () => user(jisr.state.me()), getUser: (id) => user(jisr.state.user(id)) };
export const ChannelStore = { getChannel: (id) => channel(jisr.state.channel(id)) };
export const GuildStore = { getGuild: (id) => guild(jisr.state.guild(id)), getGuilds: () => byId(jisr.state.guilds().map(guild), "id") };
export const RelationshipStore = {
  getNickname: () => undefined,
  getRelationshipType: (id) => jisr.state.relationship(id), isFriend: (id) => jisr.state.relationship(id) === 1, isBlocked: (id) => jisr.state.relationship(id) === 2,
  getFriendIDs: () => Object.entries(jisr.state.relationships()).filter(([, t]) => t === 1).map(([id]) => id), getMutableRelationships: () => new Map(Object.entries(jisr.state.relationships())),
};
export const VoiceStateStore = { getVoiceStateForUser: (id) => voice(jisr.state.voice(id)) ?? undefined, getVoiceStatesForChannel: (id) => byId(jisr.state.voiceIn(id).map(voice), "userId") };
export const SelectedChannelStore = { getVoiceChannelId: () => jisr.state.voice(jisr.state.me()?.id)?.channel_id ?? null };
const call = (method) => async ({ url, body, query }) => {
  const search = query ? "?" + Object.entries(query).map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(v)}`).join("&") : "";
  const r = await jisr.rest[method](url + search, body);
  const out = { ok: r.ok, status: r.status, text: r.text, headers: r.headers, body: r.text ? r.json() : undefined };
  if (!r.ok) throw Object.assign(new Error(`Discord answered ${r.status}`), out);
  return out;
};
export const RestAPI = { get: call("get"), post: call("post"), put: call("put"), patch: call("patch"), del: call("delete") };
export const MessageActions = {
  sendMessage: (id, m, _w, o) => send(id, m.content, o?.messageReference ? { message_reference: o.messageReference } : {}),
  editMessage: (id, message, body) => jisr.rest.patch(`/channels/${id}/messages/${message}`, body),
  deleteMessage: (id, message) => jisr.rest.delete(`/channels/${id}/messages/${message}`),
};
export const Constants = { Endpoints: { MESSAGES: (id) => `/channels/${id}/messages`, REACTIONS: (c, m, e) => `/channels/${c}/messages/${m}/reactions/${encodeURIComponent(e)}`, GUILD_MEMBER: (g, u) => `/guilds/${g}/members/${u}`, USER: (id) => `/users/${id}` } };
export const Toasts = { Type: { MESSAGE: "message", SUCCESS: "success", FAILURE: "failure" }, Position: { TOP: 0, BOTTOM: 1 }, genId: () => String(Math.random()).slice(2), show: ({ message }) => jisr.toast(message) };
export const showToast = (message) => jisr.toast(message);
export const SnowflakeUtils = { fromTimestamp: (ms) => String((BigInt(Math.floor(ms)) - 1420070400000n) << 22n), extractTimestamp: (id) => Number((BigInt(id) >> 22n) + 1420070400000n) };
