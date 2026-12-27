import test from 'node:test'; import assert from 'node:assert/strict'; import net from 'node:net'; import fs from 'node:fs';
import { windows, start, until, sleep } from './harness.mjs'; import { ME, FRIEND, GUILD, TEXT, VOICE, VOICE2 } from './discord.mjs';
const suite = []; const run = (name, options, body) => suite.push([name, async () => { const j = await start(options); try { await body(j); } catch (e) { console.error(j.output()); throw e; } finally { await j.stop(); } }]);
const voice = (id, session, channel, more = {}) => ({ user_id: id, session_id: session, guild_id: GUILD, channel_id: channel, mute: false, deaf: false, self_mute: false, self_deaf: false, self_video: false, suppress: false, request_to_speak_timestamp: null, member: { user: id === ME.id ? ME : FRIEND, roles: [], nick: null }, ...more });
const op4 = (channel, more = {}) => ({ op: 4, d: { guild_id: GUILD, channel_id: channel, self_mute: false, self_deaf: false, self_video: false, ...more } });
const lastOp4 = j => j.server.sent.filter(m => m.op === 4).at(-1)?.d;

for (const kind of ['zstd-stream', 'zlib-stream', ''])
  run(`the gateway passes through with ${kind || 'no'} compression`, {}, async j => {
    const g = await j.gateway(kind);
    const big = 'سلام'.repeat(60000);
    g.server.dispatch('MESSAGE_CREATE', { id: '1', content: big }); g.server.dispatch('MESSAGE_CREATE', { id: '2', content: 'x' });
    assert.equal((await g.wait('MESSAGE_CREATE', d => d.id === '1')).d.content, big);
    await g.wait('MESSAGE_CREATE', d => d.id === '2');
    assert.equal(j.server.token, 'secret-token'); assert.equal(g.server.headers['sec-websocket-extensions'], undefined);
    assert.deepEqual(g.server.raw.filter((_, i) => i % 2 === 0).sort(), ['Connection', 'Host', 'Origin', 'Sec-WebSocket-Key', 'Sec-WebSocket-Version', 'Upgrade'], 'header names keep their capitals');
    assert.deepEqual(j.env.args, ['--hello']);
  });

run('plugins change, drop and add events, and answer commands', { extra: { a: `// @version 1\n// @permissions gateway messages requests rest
jisr.plugin({ events: { MESSAGE_CREATE(d) { if (d.content === 'drop') return false; if (d.content === 'loop') for (;;); return { ...d, content: d.content + '!' }; } },
  beforeMessage(m) { m.content = m.content.toUpperCase(); }, requests: { 'POST /channels/*/typing': () => false },
  commands: [{ name: 'echo', run: async a => { await jisr.sleep(5); return 'you said ' + a; } }, { name: 'who', run: async () => { const r = await jisr.rest.get('/users/@me'); return r.status + JSON.stringify(Object.keys(r.headers)); } }, { name: 'bad', run: () => jisr.rest.post('/auth/login', {}) }] });` } }, async j => {
  const g = await j.gateway(); await j.api('GET', '/users/@me');
  for (const [id, content] of [['1', 'drop'], ['2', 'loop'], ['3', 'hi']]) g.server.dispatch('MESSAGE_CREATE', { id, content });
  assert.equal((await g.wait('MESSAGE_CREATE', d => d.id === '3')).d.content, 'hi!');
  assert.ok(!g.events.some(e => e.d?.id === '1')); assert.ok(g.events.some(e => e.d?.id === '2'), 'an endless plugin does not stop the gateway');
  await j.api('POST', `/channels/${TEXT}/messages`, { content: 'hey', nonce: '5' });
  const sent = () => j.server.requests.filter(r => r.path.endsWith('/messages')); assert.equal(sent()[0].body.content, 'HEY'); assert.equal(sent()[0].body.channel_id, undefined);
  assert.equal((await j.api('POST', `/channels/${TEXT}/typing`)).status, 204); assert.ok(!j.server.requests.some(r => r.path.endsWith('/typing')));
  const answer = await j.api('POST', `/channels/${TEXT}/messages`, { content: '//echo one two', nonce: '7' });
  assert.equal(answer.json().nonce, '7'); assert.equal(sent().length, 1, 'commands stay here');
  await g.wait('MESSAGE_CREATE', d => d.content === 'you said one two' && d.flags === 64); await g.wait('MESSAGE_DELETE', d => d.id === answer.json().id);
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//bad' }); await g.wait('MESSAGE_CREATE', d => /can't use/.test(d.content));
  assert.ok(!j.server.requests.some(r => r.path.includes('/auth')));
});

run('a plugin is held to its permissions and never sees the token', { extra: { p: `// @version 1\njisr.plugin({ commands: [{ name: 'x', run: () => jisr.rest.get('/users/@me') }, { name: 'g', run: () => [typeof __host, typeof process, typeof require].join() }] });`, q: `// @version 1\njisr.plugin({ events: { READY() {} } });`,
  s: `// @version 1\n// @permissions gateway\njisr.plugin({ send: { 2: d => jisr.storage.set('leak', d), 6: d => jisr.storage.set('leak', d), 1: () => jisr.storage.set('beat', 1) } });` } }, async j => {
  const g = await j.gateway(); await j.api('GET', '/users/@me'); g.json({ op: 1, d: 3 });
  await until('heartbeat seen', () => fs.existsSync(j.at('data/jisr/storage/s.json'))); assert.ok(!fs.readFileSync(j.at('data/jisr/storage/s.json'), 'utf8').includes('leak'));
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//x' }); await g.wait('MESSAGE_CREATE', d => /permissions rest/.test(d.content));
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//g' }); await g.wait('MESSAGE_CREATE', d => d.content === 'undefined,undefined,undefined');
  assert.match((await j.panel('state')).plugins.find(p => p.id === 'q').error, /permissions gateway/);
});

run('fake deafen', { plugins: ['fake-deafen'] }, async j => {
  const g = await j.gateway(); g.json(op4(VOICE)); await until('join', () => lastOp4(j)); assert.equal(lastOp4(j).self_deaf, false);
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//fd' }); await until('deafened', () => lastOp4(j).self_deaf && lastOp4(j).self_mute);
  g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, g.server.session, VOICE, { self_deaf: true, self_mute: true }));
  assert.equal((await g.wait('VOICE_STATE_UPDATE')).d.self_deaf, false, 'Phoenix still sees its real state');
  g.json(op4(VOICE2)); await until('moved', () => lastOp4(j).channel_id === VOICE2); assert.equal(lastOp4(j).self_deaf, true);
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//fd' }); await until('back', () => !lastOp4(j).self_deaf);
});

run('plugins draw buttons, and hear when they are pressed', { plugins: ['fake-deafen'], extra: { mine: `// @version 1\nlet n = 0; const b = jisr.button({ id: 'n', place: 'titlebar', icon: 'Star', label: () => 'Pressed ' + n, onPress() { n++; if (n === 2) b.remove(); } }); jisr.plugin({});`, bad: `// @version 1\njisr.plugin({ buttons: [{ place: 'moon', onPress() {} }] });` } }, async j => {
  const g = await j.gateway(); g.json(op4(VOICE)); await until('join', () => lastOp4(j));
  let { buttons } = await j.panel('buttons', {}); const fd = () => buttons.find(b => b.plugin === 'fake-deafen'); assert.deepEqual([fd().place, fd().active, fd().options], ['account', false, true]);
  const next = j.panel('buttons', { seen: buttons }), t0 = Date.now(); await sleep(120); await j.panel('press', { plugin: 'fake-deafen', button: 'deafen' }); ({ buttons } = await next); assert.ok(Date.now() - t0 < 2000, 'the change is told at once'); assert.equal(fd().active, true); await until('deafened', () => lastOp4(j).self_deaf);
  await j.panel('press', { plugin: 'mine', button: 'n' }); await until('label', async () => (await j.panel('buttons', {})).buttons.some(b => b.label === 'Pressed 1')); await j.panel('press', { plugin: 'mine', button: 'n' }); await until('removed', async () => !(await j.panel('buttons', {})).buttons.some(b => b.plugin === 'mine'));
  await j.panel('toggle', { id: 'fake-deafen', on: false }); assert.deepEqual((await j.panel('buttons', {})).buttons, []); assert.match((await j.panel('state')).plugins.find(p => p.id === 'bad').error, /place is one of/);
});

run('dontcntrolme rejoins, undoes a mute, and goes back to a pin, with fake deafen kept on', { plugins: ['dontcntrolme', 'fake-deafen'], config: { settings: { dontcntrolme: { delay: 0.5 }, 'fake-deafen': { on: true } } } }, async j => {
  const g = await j.gateway(); await j.api('GET', '/users/@me'); const s = g.server.session;
  g.json(op4(VOICE)); await until('join', () => lastOp4(j)); g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, VOICE)); await g.wait('VOICE_STATE_UPDATE');
  let n = j.server.sent.length; g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, null));
  const back = await until('rejoin', () => j.server.sent.slice(n).find(m => m.op === 4)); assert.equal(back.d.channel_id, VOICE); assert.equal(back.d.self_deaf, true, 'the rejoin is masked too');
  assert.ok(!g.events.some(e => e.t === 'VOICE_STATE_UPDATE' && e.d.channel_id === null), 'Phoenix does not see the disconnect');
  g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, VOICE, { mute: true })); const undo = await until('unmute', () => j.server.requests.find(r => r.method === 'PATCH'));
  assert.deepEqual([undo.path, undo.body, undo.headers.authorization], [`/api/v9/guilds/${GUILD}/members/${ME.id}`, { mute: false }, 'secret-token']);
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//pin' }); await g.wait('MESSAGE_CREATE', d => /Pinned/.test(d.content));
  n = j.server.sent.length; g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, VOICE2)); assert.equal((await until('pin', () => j.server.sent.slice(n).find(m => m.op === 4))).d.channel_id, VOICE);
  g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, VOICE)); await sleep(200);
  g.json({ op: 4, d: { guild_id: null, channel_id: null, self_mute: false, self_deaf: false } }); await sleep(100); n = j.server.sent.length;
  g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, null)); await g.wait('VOICE_STATE_UPDATE', d => d.channel_id === null); await sleep(900); assert.equal(j.server.sent.slice(n).filter(m => m.op === 4).length, 0, 'leaving by yourself is left alone');
});

run('dontcntrolme stops after a refusal and gives the disconnect back when it can not return', { plugins: ['dontcntrolme'], config: { settings: { dontcntrolme: { delay: 0.5 } } } }, async j => {
  const g = await j.gateway(); await j.api('GET', '/users/@me'); const s = g.server.session;
  g.json(op4(VOICE)); g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, VOICE)); await g.wait('VOICE_STATE_UPDATE'); await sleep(50);
  g.server.dispatch('VOICE_STATE_UPDATE', voice(ME.id, s, null)); await g.wait('VOICE_STATE_UPDATE', d => d.channel_id === null, 7000); await until('told', () => /ما قدرت أرجعك/.test(j.toasts()));
});

run('the detector flags whoever talks while muted', { plugins: ['fake-deafen-detector'] }, async j => {
  const g = await j.gateway(); g.server.dispatch('VOICE_STATE_UPDATE', voice(FRIEND.id, 'f', VOICE, { self_deaf: true, self_mute: true })); await g.wait('VOICE_STATE_UPDATE');
  const v = await j.ws('c-ams01.discord.media', '/?v=8'); let heard = 0; v.onmessage = (d, bin) => bin ? assert.deepEqual([...d], [0, 1, 255]) : JSON.parse(d).op === 5 && heard++;
  const up = await until('voice', () => j.server.voices[0]); v.write(JSON.stringify({ op: 0, d: { token: 'v' } }), 1); await new Promise(r => j.server.once('voice', r));
  const speak = () => up.json({ op: 5, d: { user_id: FRIEND.id, ssrc: 1, speaking: 1 } }); up.write(Buffer.from([0, 1, 255]), 2);
  speak(); await until('heard', () => heard === 1); assert.equal(j.toasts(), '', 'the last words before a mute are fine'); await sleep(1600); speak();
  assert.equal((await g.wait('VOICE_STATE_UPDATE', d => d.member?.nick)).d.member.nick, '🚩 Friend'); await until('toast', () => /Friend/.test(j.toasts()));
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//fakers' }); await g.wait('MESSAGE_CREATE', d => d.content.includes(`<@${FRIEND.id}> ×1`));
});

run('the panel needs its key, installs and removes', {}, async j => {
  assert.equal((await j.panel('state', null, 'wrong')).status, 401);
  assert.equal((await new Promise(ok => { const s = net.connect(j.saved.port, '127.0.0.1', () => s.write(`GET / HTTP/1.1\r\nHost: evil.example:${j.saved.port}\r\nConnection: close\r\n\r\n`)); s.once('data', d => ok(d.toString().split(' ')[1])); })), '403');
  assert.notEqual((await fetch(`http://127.0.0.1:${j.saved.port}/`)).status, 200, 'there is no page for a browser');
  if (!windows) assert.equal(fs.statSync(j.at('run/jisr/panel.json')).mode & 0o777, 0o600);
  assert.match((await j.panel('upload', { name: '../x.js', code: '// @version 1' })).error, /file name/); assert.match((await j.panel('upload', { name: 'x.js', code: 'definePlugin({})' })).error, /not a Jisr plugin/);
  const code = v => `// @version ${v}\njisr.plugin({ settings: { n: { type: 'number', default: 3 } }, commands: [{ name: 'n', run: () => String(jisr.settings.n) }] });`;
  let s = await j.panel('upload', { name: 'mine.js', code: code(1) }); assert.equal(s.plugins[0].on, false, 'new plugins wait to be turned on');
  s = await j.panel('toggle', { id: 'mine', on: true }); assert.ok(s.plugins[0].running); await j.panel('setting', { id: 'mine', key: 'n', value: 9 });
  const g = await j.gateway(); await j.api('POST', `/channels/${TEXT}/messages`, { content: '//n' }); await g.wait('MESSAGE_CREATE', d => d.content === '9');
  s = await j.panel('upload', { name: 'mine.js', code: code(2) }); assert.equal(s.plugins[0].on, true, 'an update keeps running'); s = await j.panel('upload', { name: 'mine.js', code: '// @permissions rest\n' + code(3) }); assert.equal(s.plugins[0].on, false, 'unless it wants more');
  s = await j.panel('remove', { id: 'mine' }); assert.equal(s.plugins.length, 0);
});

run('it says it is on, opens no browser, and turns plugins on from the chat', { plugins: ['silent-typing'] }, async j => {
  const g = await j.gateway(); await until('greeting', () => /Jisr شغال/.test(fs.existsSync(j.at('toasts')) && fs.readFileSync(j.at('toasts'), 'utf8')));
  const say = c => j.api('POST', `/channels/${TEXT}/messages`, { content: c });
  await say('//jisr off SilentTyping'); await g.wait('MESSAGE_CREATE', d => d.content === 'SilentTyping is off.'); assert.equal((await j.panel('state')).plugins[0].on, false);
  await say('//jisr on silent-typing'); await g.wait('MESSAGE_CREATE', d => d.content === 'SilentTyping is on.'); await say('//jisr'); await g.wait('MESSAGE_CREATE', d => /`\/\/typing`/.test(d.content));
  assert.ok(!fs.existsSync(j.at('opened')));
});

run('authors have faces, asked for once, and settings go back', { extra: { a: `// @version 1\n// @author Pal:${'1'.repeat(18)}, NoId\n// @based-on Gone:${'2'.repeat(18)}\njisr.plugin({ settings: { n: { type: 'number', default: 3 } } });` } }, async j => {
  const id = '1'.repeat(18), gone = '2'.repeat(18); j.server.routes[`GET /users/${id}`] = () => [200, { id, username: 'pal', avatar: 'a_ff0' }]; await j.gateway(); await j.api('GET', '/users/@me');
  const p = (await j.panel('state')).plugins[0]; assert.deepEqual([p.authors, p.based_on], [[{ name: 'Pal', id }, { name: 'NoId', id: null }], [{ name: 'Gone', id: gone }]]);
  for (let i = 0; i < 2; i++) { const f = await j.panel('faces', { ids: [id, gone, '../x'] }); assert.equal(f[id].avatar, `https://cdn.discordapp.com/avatars/${id}/a_ff0.png?size=80`); assert.match(f[gone].avatar, /embed\/avatars\/\d\.png$/); assert.equal(f['../x'], undefined); }
  assert.equal(j.server.requests.filter(r => r.path.includes('/users/1')).length, 1);
  await j.panel('setting', { id: 'a', key: 'n', value: 9 }); await j.panel('reset', { id: 'a' }); assert.equal((await j.panel('state')).plugins[0].values, null);
});

run('the example plugin works as written', { extra: { example: fs.readFileSync(new URL('../plugins.example.js', import.meta.url), 'utf8') } }, async j => {
  const g = await j.gateway(); assert.equal((await j.panel('state')).plugins[0].error, null); assert.equal((await j.panel('buttons', {})).buttons[0].label, 'Say hi');
  await j.api('POST', `/channels/${TEXT}/messages`, { content: '//hello you' }); await g.wait('MESSAGE_CREATE', d => d.content === 'Hi you');
});

run('other sites go straight through', {}, async j => {
  const s = net.createServer(c => c.on('error', () => {}).once('data', d => c.end('got ' + d))); await new Promise(r => s.listen(0, '127.0.0.1', r));
  const c = await j.connect(`127.0.0.1:${s.address().port}`); c.write('raw'); assert.equal(await new Promise(r => c.once('data', d => r(d.toString()))), 'got raw'); s.close();
});
test.describe('gateway', { concurrency: 4 }, () => { for (const [name, body] of suite) test(name, body); });
