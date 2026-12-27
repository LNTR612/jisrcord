import test from 'node:test'; import assert from 'node:assert/strict'; import crypto from 'node:crypto'; import fs from 'node:fs'; import { start, until, windows, FILES } from './harness.mjs';
const sha = b => crypto.createHash('sha256').update(b).digest('hex');
test.describe('updates', { concurrency: 3 }, () => {
  test('Jisr and its plugins update from a GitHub release, and a damaged file is refused', async () => {
    const j = await start({ installed: true, plugins: ['no-track'], config: { repo: 'someone/jisr' } });
    try {
      const files = { [FILES[0]]: Buffer.from('new program'), [FILES[1]]: Buffer.from('new library'), [FILES[2]]: Buffer.from('new pages'), 'plugins.json': Buffer.from(JSON.stringify({ fresh: { code: '// @version 1.0.0\n// @default on\njisr.plugin({});', info: '{"name":"Fresh One"}' } })) };
      const release = { version: '99.0.0', sha256: Object.fromEntries(Object.entries(files).map(([k, v]) => [k, sha(v)])) };
      const at = '/someone/jisr/releases/latest/download/';
      j.server.routes[`GET ${at}release.json`] = () => [200, JSON.stringify(release), {}];
      for (const [k, v] of Object.entries(files)) { j.server.routes[`GET ${at}${k}`] = () => [302, '', { location: `https://storage.example/${k}?sig=1` }]; j.server.routes[`GET /${k}`] = () => [200, v, {}]; }
      const before = fs.readFileSync(j.at('data/jisr/bin', FILES[0]));
      j.server.routes[`GET /${FILES[1]}`] = () => [200, 'cut off', {}];
      let r = await j.panel('update', {}); assert.match(r.report.join(), new RegExp(FILES[1].replace('.', '\\.') + ' does not match')); assert.ok(before.equals(fs.readFileSync(j.at('data/jisr/bin', FILES[0]))), 'nothing is half updated');
      let s = await j.panel('state'); assert.deepEqual(s.plugins.map(p => [p.id, p.name, p.running]), [['fresh', 'Fresh One', true]], 'plugins still update by themselves');
      j.server.routes[`GET /${FILES[1]}`] = () => [200, files[FILES[1]], {}];
      r = await j.panel('update', {}); assert.match(r.report.join(), /99\.0\.0 is ready/); assert.equal(fs.readFileSync(j.at('data/jisr/bin', FILES[0]), 'utf8'), 'new program'); if (!windows) assert.equal(fs.statSync(j.at('data/jisr/bin', FILES[0])).mode & 0o777, 0o755);
    } finally { await j.stop(); }
  });
  test('Discord comes back without the pages when they bring it down', async () => {
    const j = await start({ installed: true, pages: true, crash: true });
    try { const env = await until('second start', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_UI && e; }); assert.ok(!(env.LD_PRELOAD ?? env.JISR_LOAD).includes('pages')); assert.equal((await j.panel('state')).pages, false); j.env.pid = env.pid; } finally { await j.stop(); }
  });
  test('what plugins say shows inside Discord, not on the desktop', async () => {
    const j = await start({ installed: true, pages: true, extra: { talk: `// @version 1\njisr.plugin({ buttons: [{ id: 'b', place: 'servers', onPress: () => jisr.toast('inside') }] });` } });
    try {
      await j.gateway(); const said = []; const more = async () => said.push(...(await j.panel('buttons', {})).toasts.map(t => t.title + ':' + t.text));
      await until('greeting', async () => { await more(); return said.some(t => /^Jisr شغال/.test(t)); }); await j.panel('press', { plugin: 'talk', button: 'b' });
      await until('toast', async () => { await more(); return said.includes('talk:inside'); }); assert.ok(!fs.existsSync(j.at('toasts')), 'nothing on the desktop');
    } finally { await j.stop(); }
  });
  test('a plugin added from GitHub updates by itself, and stops when it asks for more', async () => {
    const j = await start({}); let code = '// @version 1.0\njisr.plugin({});';
    try {
      j.server.routes['GET /me/thing/main/thing.js'] = () => [200, code, {}];
      j.server.routes['GET /me/thing/main/thing.json'] = () => [200, JSON.stringify({ name: 'My Thing', authors: [{ name: 'Me', id: '1'.repeat(18) }], github: 'https://github.com/me/thing', website: 'https://thing.example' }), {}];
      let s = await j.panel('install', { url: 'https://github.com/me/thing/blob/main/thing.js' }); assert.deepEqual([s.plugins[0].name, s.plugins[0].authors[0].name, s.plugins[0].website], ['My Thing', 'Me', 'https://thing.example']); assert.deepEqual([s.plugins[0].id, s.plugins[0].on], ['thing', false]);
      await j.panel('toggle', { id: 'thing', on: true }); code = '// @version 1.1\njisr.plugin({});'; await j.panel('update', {}); s = await j.panel('state'); assert.deepEqual([s.plugins[0].version, s.plugins[0].on], ['1.1', true]);
      code = '// @version 1.2\n// @permissions rest\njisr.plugin({});'; assert.match((await j.panel('update', {})).report.join(), /more permissions/); s = await j.panel('state'); assert.deepEqual([s.plugins[0].version, s.plugins[0].on], ['1.2', false]);
      j.server.routes['GET /me/thing/main/thing.js'] = () => [200, 'oops', {}]; assert.match((await j.panel('update', {})).report.join(), /not a Jisr plugin/); assert.equal((await j.panel('state')).plugins[0].version, '1.2');
    } finally { await j.stop(); }
  });
});
