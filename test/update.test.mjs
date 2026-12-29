import test from 'node:test'; import assert from 'node:assert/strict'; import crypto from 'node:crypto'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { start, until } from './harness.mjs';
const sha = b => crypto.createHash('sha256').update(b).digest('hex');
test.describe('updates', { concurrency: 3 }, () => {
  test('Jisr and its plugins update from a GitHub release, and a damaged file is refused', async () => {
    const j = await start({ installed: true, plugins: ['no-track'] });
    try {
      const files = { jisr: Buffer.from('new program'), 'libjisr.so': Buffer.from('new library'), 'libjisr-pages.so': Buffer.from('new pages'), 'libjisr-looks.so': Buffer.from('new looks'), 'libhelper.so': Buffer.from('new helper'), 'plugins.json': Buffer.from(JSON.stringify({ fresh: { code: '// @version 1.0.0\n// @default on\njisr.plugin({});', info: '{"name":"Fresh One"}' } })) };
      const release = { version: '99.0.0', sha256: Object.fromEntries(Object.entries(files).map(([k, v]) => [k, sha(v)])) };
      const at = '/LNTR612/jisrcord/releases/latest/download/';
      j.server.routes[`GET ${at}release.json`] = () => [200, JSON.stringify(release), {}];
      for (const [k, v] of Object.entries(files)) { j.server.routes[`GET ${at}${k}`] = () => [302, '', { location: `https://storage.example/${k}?sig=1` }]; j.server.routes[`GET /${k}`] = () => [200, v, {}]; }
      const before = fs.readFileSync(j.at('data/jisr/bin/jisr'));
      j.server.routes['GET /libjisr.so'] = () => [200, 'cut off', {}];
      let r = await j.panel('update', {}); assert.match(r.report.join(), /libjisr\.so does not match/); assert.ok(before.equals(fs.readFileSync(j.at('data/jisr/bin/jisr'))), 'nothing is half updated');
      let s = await j.panel('state'); assert.deepEqual(s.plugins.map(p => [p.id, p.name, p.running]), [['fresh', 'Fresh One', true]], 'plugins still update by themselves');
      j.server.routes['GET /libjisr.so'] = () => [200, files['libjisr.so'], {}];
      r = await j.panel('update', {}); assert.match(r.report.join(), /99\.0\.0 is ready/); assert.equal(fs.readFileSync(j.at('data/jisr/bin/jisr'), 'utf8'), 'new program'); assert.equal(fs.readFileSync(j.at('data/jisr/native/libhelper.so'), 'utf8'), 'new helper'); assert.equal(fs.statSync(j.at('data/jisr/bin/jisr')).mode & 0o777, 0o755);
      // The number stays, and what was built later is still newer
      const number = (await j.panel('state')).version; Object.assign(release, { version: number, built: 200 }); files.jisr = Buffer.from('newer program'); release.sha256.jisr = sha(files.jisr); j.server.routes['GET /jisr'] = () => [200, files.jisr, {}]; fs.writeFileSync(j.at('data/jisr/bin/release.json'), JSON.stringify({ version: number, built: 100 }));
      await j.panel('update', {}); assert.equal(fs.readFileSync(j.at('data/jisr/bin/jisr'), 'utf8'), 'newer program'); assert.equal(JSON.parse(fs.readFileSync(j.at('data/jisr/bin/release.json'))).built, 200);
      fs.writeFileSync(j.at('data/jisr/bin/jisr'), 'mine'); release.built = 150; await j.panel('update', {}); assert.equal(fs.readFileSync(j.at('data/jisr/bin/jisr'), 'utf8'), 'mine', 'an older one is left alone');
    } finally { await j.stop(); }
  });
  test('a private repository is asked with the GitHub sign-in of whoever runs Jisr', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'jisr-gh-')), at = f => path.join(dir, f), gh = at('gh');
    fs.writeFileSync(at('gh.mjs'), `import fs from 'node:fs'; const a = process.argv.slice(2); fs.appendFileSync(${JSON.stringify(at('asked'))}, a.join(' ') + '\\n'); if (fs.existsSync(${JSON.stringify(at('out'))})) { console.error('HTTP 401'); process.exit(1); } process.stdout.write(fs.readFileSync(${JSON.stringify(dir)} + '/' + a[a.indexOf('--pattern') + 1]));`);
    fs.writeFileSync(gh, `#!/bin/sh\nexec node ${at('gh.mjs')} "$@"\n`, { mode: 0o755 });
    const pack = JSON.stringify({ secret: { code: '// @version 1.0.0\n// @default on\njisr.plugin({});', info: '{"name":"From gh"}' } }); fs.writeFileSync(at('plugins.json'), pack); fs.writeFileSync(at('release.json'), JSON.stringify({ version: '0.0.1', sha256: { 'plugins.json': sha(pack) } }));
    process.env.JISR_TEST_GH = gh; const j = await start({}).finally(() => delete process.env.JISR_TEST_GH);
    try {
      const r = await j.panel('update', {}); assert.match(r.report.join(), /Updated the bundled plugins \(1\)/); assert.deepEqual((await j.panel('state')).plugins.map(p => p.name), ['From gh']);
      assert.equal(fs.readFileSync(at('asked'), 'utf8').split('\n')[0], 'release download --repo LNTR612/jisrcord --pattern release.json --output -');
      fs.writeFileSync(at('out'), ''); assert.match((await j.panel('update', {})).report.join(), /no release you can see.*HTTP 401/);
    } finally { await j.stop(); fs.rmSync(dir, { recursive: true, force: true }); }
  });
  test('a release with only the Windows files is left alone', async () => { const j = await start({ installed: true, plugins: ['no-track'] }); try { const pack = JSON.stringify({ other: { code: '// @version 9.0.0' } }), release = { version: '99.0.0', built: 9e9, sha256: { 'jisr.exe': 'x', 'plugins.json': sha(pack) } }; j.server.routes['GET /LNTR612/jisrcord/releases/latest/download/release.json'] = () => [200, release]; j.server.routes['GET /LNTR612/jisrcord/releases/latest/download/plugins.json'] = () => [200, pack, {}]; assert.deepEqual((await j.panel('update', {})).report, []); assert.deepEqual((await j.panel('state')).plugins.map(p => p.id), ['no-track']); } finally { await j.stop(); } });
  test('Discord comes back without the pages when they bring it down', async () => {
    const j = await start({ installed: true, pages: true, crash: true });
    try { const env = await until('second start', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_UI && e; }); assert.ok(!env.LD_PRELOAD.includes('pages')); assert.equal((await j.panel('state')).pages, false); j.env.pid = env.pid; } finally { await j.stop(); }
  });
  test('Discord comes back without what changes it, and keeps the rest', async () => {
    const j = await start({ installed: true, looks: true, crash: true, plugins: ['plain-folder-icon', 'no-track'] });
    try { const env = await until('second start', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_LOOKS && e; }); assert.ok(!env.LD_PRELOAD.includes('looks')); assert.ok(JSON.parse(fs.readFileSync(j.at('config/jisr/config.json'))).looks_off_for); assert.ok((await j.panel('state')).plugins.every(p => p.running)); j.env.pid = env.pid; } finally { await j.stop(); }
  });
  test('one crash after another turns off one thing at a time', async () => {
    const j = await start({ installed: true, pages: true, looks: true, crash: true, plugins: ['user-voice-show', 'voice-buttons', 'mono-voices', 'plain-folder-icon', 'no-track'] });
    try {
      const env = await until('without the pages', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_UI && !e.JISR_LOOKS && e; }, 25000);
      const c = JSON.parse(fs.readFileSync(j.at('config/jisr/config.json'))); assert.ok(c.people_off_for && c.hover_off_for === c.people_off_for && c.looks_off_for === c.people_off_for && c.pages_off_for === c.people_off_for);
      const said = (await j.panel('state')).log.filter(l => /crashed/.test(l.text)).map(l => /UserVoiceShow|VoiceButtons|change it|settings pages/.exec(l.text)[0]); assert.deepEqual(said, ['UserVoiceShow', 'VoiceButtons', 'change it', 'settings pages']); j.env.pid = env.pid;
    } finally { await j.stop(); }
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
