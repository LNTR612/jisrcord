// All the plugins at once in a big account: signing in must not hold Discord up, or leave a plugin without what it asked for.
import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs'; import path from 'node:path';
import { execFileSync } from 'node:child_process'; import { start, until, sleep, windows } from './harness.mjs'; import { ME, TEXT } from './discord.mjs';
const root = path.join(import.meta.dirname, '..'), ids = ['plugins', 'dist/equicord', 'dist/equicord2', '../featherlight'].flatMap(d => fs.readdirSync(path.join(root, d)).filter(f => f.endsWith('.js')).map(f => f.slice(0, -3)));
const SERVERS = 90, CHANNELS = 110, id = (kind, a, b = 0) => String(700000000000000000n + BigInt(kind) * 10n ** 12n + BigInt(a) * 10n ** 5n + BigInt(b));
const user = n => ({ id: id(1, n), username: `user${n}`, global_name: `شخص ${n}`, avatar: 'a'.repeat(32), discriminator: '0', bot: false, public_flags: 0, avatar_decoration_data: null, primary_guild: null, clan: null });
function grow(d) {
  const [guild] = d.guilds, users = Array.from({ length: 1500 }, (_, n) => user(n));
  for (let g = 0; g < SERVERS; g++) {
    const own = structuredClone(guild), gid = id(2, g); Object.assign(own, { id: gid, name: `سيرفر ${g}`, owner_id: users[g].id }); Object.assign(own.properties, { id: gid, name: `سيرفر ${g}`, owner_id: users[g].id });
    own.roles = Array.from({ length: 50 }, (_, r) => ({ ...guild.roles[0], id: r ? id(3, g, r) : gid, name: `role ${r}`, position: r }));
    own.channels = Array.from({ length: CHANNELS }, (_, c) => ({ ...guild.channels[c % 5 ? 0 : 1], id: id(4, g, c), name: `روم-${c}`, position: c, topic: 'موضوع الروم '.repeat(4), last_message_id: id(5, g, c), permission_overwrites: Array.from({ length: 5 }, (_, o) => ({ id: id(3, g, o + 1), type: 0, allow: '1024', deny: '2048' })) }));
    own.emojis = Array.from({ length: 60 }, (_, e) => ({ id: id(6, g, e), name: `emoji${e}`, roles: [], require_colons: true, managed: false, animated: false, available: true }));
    d.guilds.push(own); d.merged_members.push([{ user_id: ME.id, roles: [id(3, g, 1)], nick: null, joined_at: '2024-01-01T00:00:00Z', flags: 0 }]);
  }
  d.users.push(...users); d.relationships.push(...users.slice(0, 150).map(u => ({ id: u.id, type: 1, nickname: null, since: '2024-01-01T00:00:00Z' })));
  d.private_channels.push(...users.slice(0, 200).map((u, n) => ({ id: id(7, n), type: 1, recipient_ids: [u.id], last_message_id: id(5, 200, n), flags: 0 })));
  d.read_state = { version: 1, partial: false, entries: d.guilds.flatMap(g => g.channels.map(c => ({ id: c.id, last_message_id: c.last_message_id, mention_count: 0, read_state_type: 0 }))) };
  return d;
}
test('every plugin signs in to a big account', { timeout: 110_000 }, async () => {
  const j = await start({ plugins: ids, installed: true, pages: true, looks: true, config: { settings: { 'message-burst': {}, 'silent-typing': {} } } });
  try {
    j.server.grow = grow; const began = Date.now(), g = await j.gateway('zstd-stream', 'secret-token', 60_000), signed = Date.now() - began;
    const people = Array.from({ length: 1500 }, (_, n) => user(n)), state = (n, g) => ({ user_id: people[n].id, channel_id: id(4, g, 0), session_id: 's' + n, self_mute: false, self_deaf: false, self_video: n % 3 === 0, mute: false, deaf: false, suppress: false });
    const presence = n => ({ user_id: people[n].id, status: 'online', client_status: { desktop: 'online' }, activities: [{ id: 'custom', name: 'Custom Status', type: 4, state: 'حالة', created_at: 1 }], processed_at_timestamp: 1 });
    g.server.dispatch('READY_SUPPLEMENTAL', { guilds: Array.from({ length: SERVERS }, (_, n) => ({ id: id(2, n), voice_states: Array.from({ length: 6 }, (_, v) => state((n * 6 + v) % 1500, n)) })), merged_members: Array.from({ length: SERVERS }, (_, n) => Array.from({ length: 6 }, (_, v) => ({ user_id: people[(n * 6 + v) % 1500].id, roles: [], nick: null }))), merged_presences: { friends: Array.from({ length: 150 }, (_, n) => presence(n)), guilds: Array.from({ length: SERVERS }, (_, n) => Array.from({ length: 25 }, (_, v) => presence((n * 25 + v) % 1500))) }, lazy_private_channels: [], disclose: [] });
    const asked = Date.now(); g.server.dispatch('MESSAGE_CREATE', { id: '1', channel_id: TEXT, type: 0, flags: 0, author: people[0], content: 'after all', attachments: [], embeds: [], mentions: [], timestamp: '2026-01-01T00:00:00Z' });
    await until('a message after it', () => g.events.find(e => e.t === 'MESSAGE_CREATE'), 60_000); const message = Date.now() - asked;
    await sleep(3000); const said = (await j.panel('state')).log.filter(l => l.level === 'error').map(l => `${l.plugin}: ${l.text.slice(0, 160)}`), all = windows ? +execFileSync('powershell', ['-NoProfile', '-Command', `[int]((Get-Process -Id ${j.child.pid}).PeakWorkingSet64 / 1KB)`], { encoding: 'utf8' }) : +/VmHWM:\s+(\d+)/.exec(fs.readFileSync(`/proc/${j.child.pid}/status`, 'utf8'))[1];
    console.log(`${ids.length} plugins: signed in after ${signed} ms, a message ${message} ms later, at most ${Math.round(all / 1024)} MB`); if (process.env.SHOW) console.log(j.output().split('\n').filter(l => /busy|too long|cut off/.test(l)).join('\n').slice(0, 6000));
    assert.deepEqual(said, []); assert.ok(!/took too long/.test(j.output()));
  } finally { await j.stop(); }
});
