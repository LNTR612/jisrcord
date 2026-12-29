// A pretend Discord: enough API, gateway and voice gateway to exercise Jisr, and to sign Phoenix in to nothing.
import http from 'node:http'; import zlib from 'node:zlib'; import { EventEmitter } from 'node:events'; import { Peer, accept } from './wire.mjs';
export const ME = { id: '100000000000000001', username: 'jisr_test', global_name: 'Jisr Test', discriminator: '0', avatar: null, bot: false, verified: true, email: 'test@example.com', mfa_enabled: false, premium_type: 2, flags: 1, public_flags: 1, phone: null, nsfw_allowed: true, premium: true, desktop: true, mobile: false, purchased_flags: 0, bio: '', banner: null, banner_color: null, accent_color: null, pronouns: '' };
export const FRIEND = { id: '100000000000000002', username: 'friend', global_name: 'Friend', discriminator: '0', avatar: null, public_flags: 0 };
export const GUILD = '200000000000000001', TEXT = '300000000000000001', VOICE = '300000000000000002', VOICE2 = '300000000000000003', DM = '300000000000000009';
const member = user => ({ user, roles: [], nick: null, avatar: null, joined_at: '2024-01-01T00:00:00.000000+00:00', deaf: false, mute: false, flags: 0, pending: false, premium_since: null, communication_disabled_until: null });
const channel = (id, type, name, position) => ({ id, type, name, position, guild_id: GUILD, permission_overwrites: [], parent_id: null, topic: null, nsfw: false, flags: 0, last_message_id: null, rate_limit_per_user: 0, ...(type === 2 ? { bitrate: 64000, user_limit: 0, rtc_region: null } : {}) });
export function ready(session) {
  const properties = { id: GUILD, name: 'Test Server', icon: null, owner_id: ME.id, description: null, banner: null, splash: null, features: [], premium_tier: 0, preferred_locale: 'en-US', verification_level: 0, default_message_notifications: 0, explicit_content_filter: 0, mfa_level: 0, nsfw: false, nsfw_level: 0, system_channel_id: null, system_channel_flags: 0, afk_channel_id: null, afk_timeout: 300, rules_channel_id: null, public_updates_channel_id: null, safety_alerts_channel_id: null, vanity_url_code: null, max_members: 500000, max_video_channel_users: 25, max_stage_video_channel_users: 50, premium_progress_bar_enabled: false, discovery_splash: null, home_header: null, application_id: null, latest_onboarding_question_id: null, hub_type: null, incidents_data: null, inventory_settings: null };
  const role = { id: GUILD, name: '@everyone', permissions: '559623605571137', position: 0, color: 0, colors: { primary_color: 0, secondary_color: null, tertiary_color: null }, hoist: false, managed: false, mentionable: false, icon: null, unicode_emoji: null, flags: 0, version: 1 };
  const guild = { id: GUILD, properties, joined_at: '2024-01-01T00:00:00.000000+00:00', member_count: 2, large: false, lazy: true, premium_subscription_count: 0, data_mode: 'full', version: 1, channels: [channel(TEXT, 0, 'general', 0), channel(VOICE, 2, 'Voice', 1), channel(VOICE2, 2, 'Other', 2)], roles: [role], emojis: [], stickers: [], threads: [], guild_scheduled_events: [], stage_instances: [], application_command_counts: {}, activity_instances: [], soundboard_sounds: [], owner_id: ME.id, name: 'Test Server' };
  return { v: 9, user: ME, users: [FRIEND], guilds: [guild], merged_members: [[{ ...member(undefined), user_id: ME.id }]], private_channels: [{ id: DM, type: 1, recipient_ids: [FRIEND.id], last_message_id: null, flags: 0, is_spam: false }], relationships: [{ id: FRIEND.id, type: 1, nickname: null, since: '2024-01-01T00:00:00.000000+00:00', user: FRIEND }], session_id: session, session_type: 'normal', sessions: [{ session_id: session, status: 'online', activities: [], client_info: { version: 0, os: 'linux', client: 'desktop' } }], resume_gateway_url: 'wss://gateway.discord.gg', analytics_token: 'x', auth_session_id_hash: 'x', country_code: 'SA', geo_ordered_rtc_regions: ['rotterdam'], read_state: { version: 0, partial: false, entries: [] }, user_guild_settings: { version: 0, partial: false, entries: [] }, user_settings_proto: '', guild_join_requests: [], guild_experiments: [], experiments: [], friend_suggestion_count: 0, connected_accounts: [], consents: { personalization: { consented: false } }, api_code_version: 1, auth: {}, tutorial: null, notification_settings: { flags: 0 }, static_client_session_id: 'x', apex_experiments: { fingerprint: '', assignments: [] }, notes: {}, game_relationships: [], explicit_content_scan_version: 2, broadcaster_user_ids: [], linked_users: [], feature_flags: { disabled_gateway_events: [], disabled_functions: [] }, _trace: [] };
}
/** Another account of the same person, in a server of its own and in the shared one. */
export const SECOND = { ...ME, id: '100000000000000003', username: 'second', global_name: 'Second' }, GUILD2 = '200000000000000002', TEXT2 = '300000000000000021';
export function readySecond(session) {
  const d = ready(session), own = structuredClone(d.guilds[0]);
  Object.assign(own, { id: GUILD2, name: 'Own Server' }); Object.assign(own.properties, { id: GUILD2, name: 'Own Server' }); own.channels = [channel(TEXT2, 0, 'own', 0)]; own.roles[0].id = GUILD2;
  return { ...d, user: SECOND, guilds: [d.guilds[0], own], merged_members: [d.merged_members[0], d.merged_members[0]], relationships: [], private_channels: [] };
}
export function discord({ log = () => {}, routes = {} } = {}) {
  const it = new EventEmitter();
  Object.assign(it, { routes, requests: [], sent: [], gateways: [], voices: [] });
  const server = http.createServer(async (q, r) => {
    const parts = []; for await (const c of q) parts.push(c);
    const raw = Buffer.concat(parts), path = q.url.split('?')[0];
    let body = raw.toString(); try { body = JSON.parse(body); } catch {}
    const seen = { method: q.method, host: q.headers.host, path, url: q.url, body, headers: q.headers };
    it.requests.push(seen); log('HTTP', q.method, q.headers.host + q.url);
    const api = path.replace(/^\/api\/v\d+/, '');
    const made = it.routes[`${q.method} ${api}`]?.(seen);
    if (made?.[2]) { r.writeHead(made[0], made[2]); return r.end(made[1]); }
    const [status, out] = made ?? (q.method === 'POST' && /^\/channels\/\d+\/messages$/.test(api) ? [200, { id: '900', channel_id: api.split('/')[2], author: ME, ...body }] : q.method === 'GET' && api === '/users/@me/settings-proto/1' ? [200, { settings: '' }] : q.method === 'GET' ? [404, { message: '404: Not Found', code: 0 }] : [204, null]);
    r.writeHead(status, { 'content-type': 'application/json' }); r.end(out === null ? undefined : JSON.stringify(out));
  });
  server.on('upgrade', (q, socket, head) => {
    socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept(q.headers['sec-websocket-key'])}\r\n\r\n`);
    const peer = new Peer(socket, { head }); peer.url = q.url; peer.host = q.headers.host; peer.headers = q.headers; peer.raw = q.rawHeaders;
    log('WS', q.headers.host + q.url);
    if (/discord\.media/.test(q.headers.host)) {
      it.voices.push(peer); peer.json = o => peer.write(JSON.stringify(o), 1);
      peer.onmessage = (d, bin) => { it.emit('voice', bin ? d : JSON.parse(d), peer); if (!bin) log('VOICE', d.toString().slice(0, 300)); };
      return peer.json({ op: 8, d: { v: 8, heartbeat_interval: 41250 } });
    }
    const zip = /compress=zstd/.test(q.url) ? zlib.createZstdCompress() : /compress=zlib/.test(q.url) ? zlib.createDeflate() : null;
    const flush = zip && (/zstd/.test(q.url) ? zlib.constants.ZSTD_e_flush : zlib.constants.Z_SYNC_FLUSH);
    let queue = Promise.resolve(), seq = 0;
    peer.json = o => (queue = queue.then(() => new Promise(done => {
      const text = JSON.stringify(o);
      if (!zip) { peer.write(text, 1); return done(); }
      const out = [], on = c => out.push(c); zip.on('data', on);
      zip.write(text); zip.flush(flush, () => setImmediate(() => { zip.off('data', on); peer.write(Buffer.concat(out), 2); done(); }));
    })));
    peer.dispatch = (t, d) => peer.json({ t, s: ++seq, op: 0, d });
    peer.onmessage = d => {
      const m = JSON.parse(d); it.sent.push(m); log('GW', d.toString().slice(0, 200)); it.emit('gateway', m, peer);
      if (m.op === 1) peer.json({ op: 11 });
      if (m.op === 2) { peer.session = 'sess' + it.gateways.length; it.token = m.d.token; peer.dispatch('READY', (it.grow ?? (d => d))((m.d.token === 'second-token' ? readySecond : ready)(peer.session))); peer.dispatch('READY_SUPPLEMENTAL', { guilds: [{ id: GUILD, voice_states: [], embedded_activities: [], activity_instances: [] }], merged_members: [[]], merged_presences: { friends: [], guilds: [[]] }, lazy_private_channels: [], disclose: [] }); }
    };
    it.gateways.push(peer); peer.json({ op: 10, d: { heartbeat_interval: 41250, _trace: [] } });
  });
  it.listen = () => new Promise(done => server.listen(0, '127.0.0.1', () => { it.address = `127.0.0.1:${server.address().port}`; done(it); }));
  it.close = () => { server.close(); server.closeAllConnections(); for (const p of [...it.gateways, ...it.voices]) p.socket.destroy(); };
  return it;
}
if (import.meta.main) { const it = await discord({ log: (...a) => console.log(...a) }).listen(); console.log(it.address); }
