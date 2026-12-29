// All the plugins at once, which nobody runs but everybody could: they must not trip over each other.
import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs'; import path from 'node:path'; import { execFileSync } from 'node:child_process';
import { start, until, sleep, windows } from './harness.mjs'; import { ME, FRIEND, GUILD, TEXT, VOICE, VOICE2, DM } from './discord.mjs';
const root = path.join(import.meta.dirname, '..'), ids = ['plugins', 'dist/equicord', 'dist/equicord2', '../featherlight'].flatMap(d => fs.readdirSync(path.join(root, d)).filter(f => f.endsWith('.js')).filter(f => !windows || (!['arabic.js', 'volume-booster.js'].includes(f) && !/^\/\/ @looks /m.test(fs.readFileSync(path.join(root, d, f), 'utf8')))).map(f => f.slice(0, -3))); // the rest is not made for Windows yet
const quietly = { 'message-burst': {}, 'silent-typing': {} };
test('every plugin runs beside every other', async () => {
  const j = await start({ plugins: ids, installed: true, pages: true, config: { settings: quietly } });
  try {
    const g = await j.gateway(); let s = await j.panel('state'); assert.equal(s.plugins.length, ids.length); assert.deepEqual(s.plugins.filter(p => !p.running || p.error).map(p => [p.id, p.error]), []);
    const voice = (u, c, more = {}) => g.server.dispatch('VOICE_STATE_UPDATE', { user_id: u.id, guild_id: GUILD, channel_id: c, session_id: u === ME ? g.server.session : 'f', self_mute: false, self_deaf: false, member: { user: u, nick: null, roles: [] }, ...more });
    voice(ME, VOICE); voice(FRIEND, VOICE); voice(FRIEND, VOICE2, { self_deaf: true }); voice(FRIEND, null);
    for (let i = 0; i < 60; i++) g.server.dispatch('MESSAGE_CREATE', { id: String(1000 + i), channel_id: i % 5 ? TEXT : DM, ...(i % 5 && { guild_id: GUILD, member: { nick: null, roles: [] } }), type: 0, flags: 0, author: i % 7 ? FRIEND : ME, content: `message ${i} https://x.y/?a=${i}`, attachments: [], embeds: [], mentions: [], timestamp: '2026-01-01T00:00:00Z' });
    g.server.dispatch('MESSAGE_UPDATE', { id: '1001', channel_id: TEXT, guild_id: GUILD, content: 'changed' }); g.server.dispatch('MESSAGE_DELETE', { id: '1002', channel_id: TEXT, guild_id: GUILD });
    g.server.dispatch('PRESENCE_UPDATE', { user: { id: FRIEND.id }, status: 'online', client_status: { desktop: 'online' }, activities: [{ name: 'Spotify', details: 'Song', type: 2 }] });
    g.server.dispatch('CALL_CREATE', { channel_id: DM, ringing: [ME.id] }); g.server.dispatch('TYPING_START', { channel_id: TEXT, user_id: FRIEND.id }); g.server.dispatch('RELATIONSHIP_REMOVE', { id: FRIEND.id, type: 1 });
    g.json({ op: 3, d: { status: 'online', since: 0, afk: false, activities: [{ name: 'Game', type: 0 }] } }); g.json({ op: 4, d: { guild_id: GUILD, channel_id: VOICE, self_mute: false, self_deaf: false } });
    await until('the last message', () => g.events.find(e => e.t === 'MESSAGE_CREATE' && e.d.id === '1059'), 15000);
    const sent = await j.api('POST', `/channels/${TEXT}/messages`, { content: 'hello there', nonce: '1' }); assert.equal(sent.status, 200);
    await j.api('POST', `/channels/${TEXT}/messages`, { content: '//jisr help' }); await g.wait('MESSAGE_CREATE', d => d.flags === 64 && d.content.includes('roomlog'));
    // Commands of two plugins under one name would leave one of them out of reach
    const names = s.plugins.flatMap(p => p.commands.map(c => c.name)); assert.deepEqual(names.filter((n, i) => names.indexOf(n) !== i), []);
    await sleep(500); s = await j.panel('state'); assert.deepEqual(s.plugins.filter(p => !p.running || p.error).map(p => p.id), []); assert.deepEqual(s.log.filter(l => l.level === 'error').map(l => [l.plugin, l.text]), []);
    const rss = windows ? +execFileSync('powershell', ['-NoProfile', '-Command', `[int]((Get-Process -Id ${j.child.pid}).WorkingSet64 / 1KB)`], { encoding: 'utf8' }) : +/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${j.child.pid}/status`, 'utf8'))[1]; console.log(`${ids.length} plugins, ${Math.round(rss / 1024)} MB`);
  } catch (e) { console.error(j.output().slice(-1500)); throw e; } finally { await j.stop(); }
});
