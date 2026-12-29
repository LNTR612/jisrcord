#!/usr/bin/env node
// Tries everything a plugin has, one plugin at a time, on a pretend Discord: every row, button, window, setting and drawing.
//   node tools/exercise.mjs --out <file.json> <plugin.js> ...
import fs from 'node:fs'; import path from 'node:path'; import { parseArgs } from 'node:util';
import { start, until, sleep } from '../test/harness.mjs'; import { ME, FRIEND, GUILD, TEXT, VOICE, VOICE2, DM } from '../test/discord.mjs';
const { values: opt, positionals: files } = parseArgs({ allowPositionals: true, options: { out: { type: 'string' }, at: { type: 'string', default: '5' } } });
const res = {}, short = (v, n = 160) => { const t = typeof v === 'string' ? v : JSON.stringify(v) ?? ''; return t.length > n ? t.slice(0, n) + '…' : t; };
const words = node => !node ? '' : typeof node === 'string' ? node : Array.isArray(node) ? node.map(words).filter(Boolean).join(' | ') : [node.title, node.text, node.label, node.type === 'input' && `<${node.placeholder ?? node.id}>`, words(node.children)].filter(Boolean).join(' | ');
const acts = (node, out = []) => { if (Array.isArray(node)) node.forEach(n => acts(n, out)); else if (node && typeof node === 'object') { if (node.action && !node.disabled) out.push(node); acts(node.children, out); } return out; };
async function one(file) {
  const id = 'x-' + path.basename(file, '.js'), did = [], j = await start({ installed: true, pages: true, extra: { [id]: fs.readFileSync(file, 'utf8') } });
  const r = res[id.slice(2)] = { did };
  try {
    const g = await j.gateway(); await j.api('GET', '/users/@me');
    const cdn = 'https://cdn.discordapp.com', now = new Date().toISOString();
    const hear = (mid, content, more = {}) => g.server.dispatch('MESSAGE_CREATE', { id: mid, channel_id: TEXT, guild_id: GUILD, type: 0, flags: 0, author: FRIEND, member: { nick: 'Pal', roles: [], joined_at: '2024-01-01T00:00:00Z' }, content, attachments: [], embeds: [], mentions: [], timestamp: now, ...more });
    j.server.routes[`GET /channels/${TEXT}/messages`] ??= () => [200, []];
    const talk = () => {
      hear('1300000000000000001', 'run 10 km at 5pm <:cat:700000000000000009> /s c2VjcmV0IHBsYW4= discord.gg/abc https://open.spotify.com/track/abc');
      hear('1300000000000000002', 'mine', { author: ME }); hear('1300000000000000003', '', { attachments: [{ id: '5', filename: 'a.png', size: 9, url: cdn + '/attachments/1/2/a.png', proxy_url: cdn + '/attachments/1/2/a.png', content_type: 'image/png', width: 9, height: 9 }], sticker_items: [{ id: '700000000000000001', name: 'Cat', format_type: 1 }], embeds: [{ type: 'rich', title: 'T', description: 'D' }] });
      hear('1300000000000000004', `hey <@${ME.id}> https://discord.com/channels/${GUILD}/${TEXT}/1300000000000000001`, { mentions: [ME] }); hear('1300000000000000005', 'dm', { channel_id: DM, guild_id: undefined });
    };
    await j.api('GET', `/channels/${TEXT}/messages`); const events0 = g.events.length; talk();
    const list = async (...a) => { const x = await j.panel(...a); return Array.isArray(x) ? x : Object.keys(x).filter(k => /^\d+$/.test(k)).map(k => x[k]); };
    const v = (u, c) => g.server.dispatch('VOICE_STATE_UPDATE', { user_id: u, guild_id: GUILD, channel_id: c, session_id: u === ME.id ? g.server.session : 'f', self_mute: false, self_deaf: false, mute: false, deaf: false, member: { user: u === ME.id ? ME : FRIEND, roles: [] } });
    v(ME.id, VOICE); v(FRIEND.id, VOICE); g.server.dispatch('PRESENCE_UPDATE', { user: { id: FRIEND.id }, status: 'online', client_status: { mobile: 'online' }, activities: [{ name: 'Game', type: 0 }] });
    g.server.dispatch('TYPING_START', { channel_id: TEXT, guild_id: GUILD, user_id: FRIEND.id, timestamp: 1 });
    await sleep(350);
    let p = (await j.panel('state')).plugins.find(p => p.id === id);
    Object.assign(r, { running: p?.running, error: p?.error?.split('\n')[0], settings: Object.entries(p?.settings ?? {}).sort((a, b) => a[1].at - b[1].at).map(([k, s]) => `${k}:${s.type}`), commands: (p?.commands ?? []).map(c => c.name) });
    if (!p?.running) return;
    let tick = j.server.requests.length, sent = j.server.sent.length;
    const news = async () => {
      await sleep(70); const { toasts = [] } = await j.panel('buttons', {}), out = [];
      for (const t of toasts) {
        if (t.redraw || t.css !== undefined || t.title === 'Jisr شغال' || /فيه Discord ثاني/.test(t.title ?? '')) continue;
        out.push(t.window ? { window: t.window } : t.page ? { page: short(t.page) } : t);
      }
      for (const q of j.server.requests.slice(tick)) if (!/science|^\/api\/v9\/users\/@me$/.test(q.path)) out.push(`${q.method} ${q.path.replace('/api/v9', '')} ${short(q.body ?? '', 110)}`); tick = j.server.requests.length;
      for (const m of j.server.sent.slice(sent)) if (![1, 14, 37].includes(m.op)) out.push(`op ${m.op} ${short(m.d, 110)}`); sent = j.server.sent.length;
      return out;
    };
    const say = (what, out) => did.push(what + ' → ' + (out.map(o => o.window ? `[${o.window.title}] ${short(words(o.window.body), 220)}${o.window.footer?.length ? ' {' + o.window.footer.map(f => f.label).join(',') + '}' : ''}` : short(o, 220)).join(' ;; ') || '·'));
    const press = async (button, target, item) => j.panel('press', { plugin: id, button, ...(target && { target }), ...(item !== undefined && { item }) });
    const inWindow = async (what, out) => { for (const { window: w } of out.filter(o => o.window).slice(0, 1)) {
      for (const n of [...acts(w.body).slice(0, 4), ...(w.footer ?? [])].slice(0, 5)) { await press('window:' + w.id, null, JSON.stringify({ action: n.action, value: n.type === 'input' ? 'abc' : n.type === 'switch' ? 'true' : n.type === 'select' ? n.options?.at(-1)?.value : n.type === 'tabs' ? n.items?.at(-1)?.id : null })); say(`${what} ▸ ${n.label ?? n.id ?? n.action}`, await news()); }
      await press('window:' + w.id, null, JSON.stringify({ action: '\u0001close' })); } };
    say('at start', await news());
    // Drawn at messages, names and members
    for (const [kind, ids] of [['message', ['1300000000000000001', '1300000000000000003', '1300000000000000004']], ['name', ['1300000000000000001', '1300000000000000002']], ['member', [FRIEND.id, ME.id]]]) for (const one of ids) { let d = await list('drawn', { kind, id: one }); if (!d.length) { await sleep(120); d = await list('drawn', { kind, id: one }); } if (d.length) did.push(`draws ${kind} → ${short(d, 300)}`); }
    for (const u of [FRIEND.id]) for (const s of await list('profile', { user: u })) { did.push(`profile → ${short(s, 200)}`); await press(s.button, { user: u }); const out = await news(); say('profile press', out); await inWindow('profile', out); }
    // Every button and every row of every menu
    const targets = { 'user-menu': [{ user: FRIEND.id }, { user: ME.id }], 'server-menu': [{ server: GUILD }], 'channel-menu': [{ channel: TEXT }, { channel: VOICE }, { channel: DM }], 'message-menu': ['1', '2', '3', '4'].map(n => ({ message: '130000000000000000' + n, channel: TEXT })) };
    for (const b of (await j.panel('buttons', {})).buttons) for (const t of targets[b.place] ?? [null]) {
      if (b.place === 'profile' || b.place === 'card') continue;
      if (!t) { await press(b.id); const out = await news(); say(`${b.place} "${short(b.label, 50)}"`, out); await inWindow(b.label, out); continue; }
      const said = await j.panel('belongs', { plugin: id, button: b.id, target: t }); if (!said.yes) continue;
      const rows = said.row?.items?.length ? said.row.items : b.items?.length ? b.items : [{ label: said.row?.label ?? b.label }];
      for (const i of rows.slice(0, 12)) { const n = tick; await press(b.id, t, i.id); const out = await news(); say(`${b.place} ${Object.keys(t).at(0)}${t.message?.slice(-1) ?? ''} "${short((said.row?.label ?? '') + (i.label !== said.row?.label ? ' › ' + i.label : ''), 80)}"`, out); await inWindow(i.label, out); }
    }
    // What is sent, and what arrives
    const send = async (content, method = 'POST', at = '') => { const n = j.server.requests.length; await j.api(method, `/channels/${TEXT}/messages${at}`, { content, nonce: '1' }); await sleep(60); const m = j.server.requests.slice(n).filter(q => /messages/.test(q.path)).map(q => q.body?.content); if (m[0] !== content || m.length !== 1) did.push(`sending "${content}" → ${short(m)}`); };
    await send('hello world, brb'); await send('fixed', 'PATCH', '/1300000000000000002'); tick = j.server.requests.length;
    { const n = j.server.requests.length; await j.api('POST', `/channels/${TEXT}/typing`); if (j.server.requests.length === n) did.push('typing is not sent'); await j.api('POST', '/science', {}); }
    g.server.dispatch('MESSAGE_DELETE', { id: '1300000000000000001', channel_id: TEXT, guild_id: GUILD }); g.server.dispatch('CALL_CREATE', { channel_id: DM, ringing: [ME.id] }); g.server.dispatch('RELATIONSHIP_REMOVE', { id: FRIEND.id, type: 1 }); g.server.dispatch('GUILD_CREATE', { id: '99999', name: 'New', channels: [], roles: [] }); v(FRIEND.id, VOICE2); v(FRIEND.id, null);
    await j.panel('saw', { event: 'channel-select', id: DM }); await j.panel('saw', { event: 'keydown', data: { key: 'f1', keyChar: null, ctrl: false, alt: false, shift: false, meta: false, repeat: false } }); await sleep(120);
    say('after events', await news());
    const got = g.events.slice(events0); const seen = got.filter(e => e.t === 'MESSAGE_CREATE'); if (!seen.some(e => e.d.id.endsWith('05'))) did.push('a message was hidden'); for (const e of seen) { if (e.d.id.endsWith('01') && !e.d.content.startsWith('run 10 km at 5pm <:cat:700000000000000009> /s c2V')) did.push('changed what was written → ' + short(e.d.content)); } for (const e of got.filter(e => e.t === 'MESSAGE_UPDATE').slice(0, 3)) did.push('changed a message → ' + short({ content: e.d.content, embeds: e.d.embeds, flags: e.d.flags })); if (!got.some(e => e.t === 'MESSAGE_DELETE')) did.push('a deletion was hidden');
    // The parts of its settings it draws, and each switch
    for (const [k, s] of Object.entries(p.settings ?? {})) if (s.type === 'open') { await j.panel('setting', { id, key: k, value: true }); const out = await news(); say(`setting ${k}`, out); await inWindow(k, out); } else if (s.type === 'switch') { await j.panel('setting', { id, key: k, value: !(p.values?.[k] ?? s.default) }); }
    await sleep(80); say('switches flipped', await news());
    await j.panel('toggle', { id, on: false }); await sleep(60);
  } catch (e) { r.broke = e.message.slice(0, 200); } finally { try { r.log = [...new Set((await j.panel('state')).log.filter(l => l.plugin === id && l.level === 'error').map(l => short(l.text.split('\n').slice(0, 2).join(' @ '), 220)))].slice(0, 6); } catch {} await j.stop(); }
}
const queue = [...files]; await Promise.all(Array.from({ length: +opt.at }, async () => { for (let f; (f = queue.shift());) await one(f).catch(e => (res[path.basename(f, '.js')] = { broke: e.message.slice(0, 200) })); }));
fs.writeFileSync(opt.out, JSON.stringify(res, null, 1)); const all = Object.entries(res); console.log(`${all.length} tried, ${all.filter(([, r]) => r.running && !r.broke && !r.log?.length).length} without an error`);
