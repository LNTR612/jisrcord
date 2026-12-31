import test from 'node:test'; import assert from 'node:assert/strict'; import crypto from 'node:crypto'; import zlib from 'node:zlib'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { start, until, windows, FILES, LOOKS, library } from './harness.mjs';
const sha = b => crypto.createHash('sha256').update(b).digest('hex');
test.describe('updates', { concurrency: 3 }, () => {
  test('Jisr and its plugins update from a GitHub release, and a damaged file is refused', async () => {
    const j = await start({ installed: true, plugins: ['no-track'], config: { repo: 'someone/jisr' } });
    try {
      const files = { [FILES[0]]: Buffer.from('new program'), [FILES[1]]: Buffer.from('new library'), [FILES[2]]: Buffer.from('new pages'), [LOOKS]: Buffer.from('new looks'), [library('helper')]: Buffer.from('new helper'), 'plugins.json': Buffer.from(JSON.stringify({ fresh: { code: '// @version 1.0.0\n// @default on\njisr.plugin({});', info: '{"name":"Fresh One"}' } })) };
      const release = { version: '99.0.0', sha256: Object.fromEntries(Object.entries(files).map(([k, v]) => [k, sha(v)])) };
      const at = '/someone/jisr/releases/latest/download/';
      j.server.routes[`GET ${at}release.json`] = () => [200, JSON.stringify(release), {}];
      for (const [k, v] of Object.entries(files)) { j.server.routes[`GET ${at}${k}`] = () => [302, '', { location: `https://storage.example/${k}?sig=1` }]; j.server.routes[`GET /${k}`] = () => [200, v, {}]; }
      const before = fs.readFileSync(j.at('data/jisr/bin', FILES[0]));
      j.server.routes[`GET /${FILES[1]}`] = () => [200, 'cut off', {}];
      let r = await j.panel('update', {}); assert.match(r.report.join(), new RegExp(FILES[1].replace('.', '\\.') + ' does not match')); assert.ok(before.equals(fs.readFileSync(j.at('data/jisr/bin', FILES[0]))), 'nothing is half updated');
      let s = await j.panel('state'); assert.deepEqual(s.plugins.map(p => [p.id, p.name, p.running]), [['fresh', 'Fresh One', true]], 'plugins still update by themselves');
      j.server.routes[`GET /${FILES[1]}`] = () => [200, files[FILES[1]], {}];
      r = await j.panel('update', {}); assert.match(r.report.join(), /99\.0\.0 is ready/); assert.equal(fs.readFileSync(j.at('data/jisr/bin', FILES[0]), 'utf8'), 'new program'); assert.equal(fs.readFileSync(j.at('data/jisr/native', library('helper')), 'utf8'), 'new helper'); if (!windows) assert.equal(fs.statSync(j.at('data/jisr/bin', FILES[0])).mode & 0o777, 0o755);
      // The number says nothing: what was built later is newer
      const number = (await j.panel('state')).version; Object.assign(release, { version: '0.0.1', program: number, built: 200 }); files[FILES[0]] = Buffer.from('newer program'); release.sha256[FILES[0]] = sha(files[FILES[0]]); j.server.routes[`GET /${FILES[0]}`] = () => [200, files[FILES[0]], {}]; fs.writeFileSync(j.at('data/jisr/bin/release.json'), JSON.stringify({ version: number, built: 100 }));
      await j.panel('update', {}); assert.equal(fs.readFileSync(j.at('data/jisr/bin', FILES[0]), 'utf8'), 'newer program'); assert.equal(JSON.parse(fs.readFileSync(j.at('data/jisr/bin/release.json'))).built, 200);
      fs.writeFileSync(j.at('data/jisr/bin', FILES[0]), 'mine'); release.built = 150; await j.panel('update', {}); assert.equal(fs.readFileSync(j.at('data/jisr/bin', FILES[0]), 'utf8'), 'mine', 'an older one is left alone');
    } finally { await j.stop(); }
  });
  test('the public repository has a release for Windows alone', { skip: !windows }, async () => {
    const j = await start({ config: { repo: 'LNTR612/jisrcord' } }), pack = JSON.stringify({ open: { code: '// @version 1.0.0\njisr.plugin({});', info: '{"name":"For all"}' } }), at = '/LNTR612/jisrcord/releases/download/windows-beta/';
    try {
      j.server.routes[`GET ${at}release.json`] = () => [200, JSON.stringify({ version: '0.0.1', sha256: { 'plugins.json': sha(pack) } }), {}]; j.server.routes[`GET ${at}plugins.json`] = () => [200, pack, {}];
      assert.match((await j.panel('update', {})).report.join(), /Updated the bundled plugins \(1\)/); assert.ok(!j.server.requests.some(r => /releases\/latest/.test(r.url)));
    } finally { await j.stop(); }
  });
  test('a private repository is asked with the GitHub sign-in of whoever runs Jisr', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'jisr-gh-')), at = f => path.join(dir, f), gh = at(windows ? 'gh.cmd' : 'gh');
    fs.writeFileSync(at('gh.mjs'), `import fs from 'node:fs'; const a = process.argv.slice(2); fs.appendFileSync(${JSON.stringify(at('asked'))}, a.join(' ') + '\\n'); if (fs.existsSync(${JSON.stringify(at('out'))})) { console.error('HTTP 401'); process.exit(1); } process.stdout.write(fs.readFileSync(${JSON.stringify(dir)} + '/' + a[a.indexOf('--pattern') + 1]));`);
    fs.writeFileSync(gh, windows ? '@node "%~dp0gh.mjs" %*' : `#!/bin/sh\nexec node ${at('gh.mjs')} "$@"\n`, { mode: 0o755 });
    const pack = JSON.stringify({ secret: { code: '// @version 1.0.0\n// @default on\njisr.plugin({});', info: '{"name":"From gh"}' } }); fs.writeFileSync(at('plugins.json'), pack); fs.writeFileSync(at('release.json'), JSON.stringify({ version: '0.0.1', sha256: { 'plugins.json': sha(pack) } }));
    process.env.JISR_TEST_GH = gh; const j = await start({ config: { repo: 'someone/private' } }).finally(() => delete process.env.JISR_TEST_GH);
    try {
      const r = await j.panel('update', {}); assert.match(r.report.join(), /Updated the bundled plugins \(1\)/); assert.deepEqual((await j.panel('state')).plugins.map(p => p.name), ['From gh']);
      assert.equal(fs.readFileSync(at('asked'), 'utf8').split('\n')[0], 'release download --repo someone/private --pattern release.json --output -');
      fs.writeFileSync(at('out'), ''); assert.match((await j.panel('update', {})).report.join(), /no release you can see.*HTTP 401/);
    } finally { await j.stop(); fs.rmSync(dir, { recursive: true, force: true }); }
  });
  test('a release with only the other system\'s files is left alone', async () => { const j = await start({ installed: true, config: { repo: 'someone/both' }, plugins: ['no-track'] }); try { const pack = JSON.stringify({ other: { code: '// @version 9.0.0' } }), release = { version: '99.0.0', built: 9e9, sha256: { [FILES[0] === 'jisr' ? 'jisr.exe' : 'jisr']: 'x', 'plugins.json': sha(pack) } }; j.server.routes['GET /someone/both/releases/latest/download/release.json'] = () => [200, release]; j.server.routes['GET /someone/both/releases/latest/download/plugins.json'] = () => [200, pack, {}]; assert.deepEqual((await j.panel('update', {})).report, []); assert.deepEqual((await j.panel('state')).plugins.map(p => p.id), ['no-track']); } finally { await j.stop(); } });
  test('Discord comes back without the pages when they bring it down', async () => {
    const j = await start({ installed: true, pages: true, crash: true });
    try { const env = await until('second start', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_UI && e; }); assert.ok(!(env.LD_PRELOAD ?? env.JISR_LOAD).includes('pages')); assert.equal((await j.panel('state')).pages, false); j.env.pid = env.pid; } finally { await j.stop(); }
  });
  test('Discord comes back without the libraries plugins run in it', async () => {
    const j = await start({ installed: true, pages: true, crash: true, plugins: ['featherlight', 'no-track'] });
    try { const env = await until('last start', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_UI && e; }, 20000); const saved = JSON.parse(fs.readFileSync(j.at('config/jisr/config.json'))); assert.ok(saved.looks_off_for && saved.pages_off_for); assert.deepEqual((await j.panel('buttons', {})).natives, []); j.env.pid = env.pid; } finally { await j.stop(); }
  });
  test('a Phoenix nobody updates is, also when its program is gone', { skip: !windows }, async () => {
    // A tar with one file, as Discord packs it
    const other = await start({}), program = fs.readFileSync(JSON.parse(fs.readFileSync(other.at('config/jisr/config.json'))).phoenix); await other.stop(); const head = Buffer.alloc(512), put = (at, text) => head.write(text, at);
    put(0, 'files/Discord.exe'); put(100, '0000755\0'); put(108, '0000000\0'); put(116, '0000000\0'); put(124, program.length.toString(8).padStart(11, '0') + '\0'); put(136, '00000000000\0'); put(148, '        '); put(156, '0'); put(257, 'ustar\0' + '00'); put(148, [...head].reduce((a, b) => a + b, 0).toString(8).padStart(6, '0') + '\0 ');
    const pack = zlib.brotliCompressSync(Buffer.concat([head, program, Buffer.alloc((512 - program.length % 512) % 512 + 1024)]), { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 1 } }), latest = { full: { host_version: [9, 0, 7], package_sha256: sha(pack), url: 'https://stable.dl2.discordapp.net/distro/full.distro' } };
    const j = await start({ installed: true, config: { phoenix: null }, prepare: at => { fs.mkdirSync(at('data/DiscordPhoenix/app'), { recursive: true }); fs.writeFileSync(at('data/DiscordPhoenix/app/Discord.exe'), program); fs.writeFileSync(at('data/DiscordPhoenix/app/discord_media_core.dll'), ''); fs.mkdirSync(at('data/jisr/phoenix/9.0.7'), { recursive: true }); fs.writeFileSync(at('data/jisr/phoenix/9.0.7/left.kef'), 'x'); fs.writeFileSync(at('data/jisr/phoenix/current.txt'), '9.0.7'); } });
    try {
      j.server.routes['GET /api/updates/distributions/phoenix/manifests/latest'] = () => [200, latest]; j.server.routes['GET /distro/full.distro'] = () => [200, pack, { 'content-type': 'application/octet-stream', 'content-length': pack.length }];
      await j.panel('update', {}); await until('told', () => /Discord Phoenix 9\.0\.7/.test(fs.readFileSync(j.at('data/jisr/jisr.log'), 'utf8')) && fs.existsSync(j.at('data/jisr/phoenix/9.0.7/Discord.exe')), 9000); assert.ok(!fs.existsSync(j.at('data/jisr/phoenix/9.0.7/left.kef'))); await until('a restart is offered', async () => (await j.panel('state')).restart);
    } finally { await j.stop(); }
  });
  test('where Discord crashed is written down', { skip: !windows && 'jisr.dll does this' }, async () => {
    const j = await start({ installed: true, fault: true });
    try { const said = await until('written', () => fs.existsSync(j.at('data/jisr/crash.txt')) && fs.readFileSync(j.at('data/jisr/crash.txt'), 'utf8')); assert.match(said, /^\d{4}-\d\d-\d\dT[\d:]+Z c0000005 at [0-9a-f]+\+[0-9a-f]+ from( [0-9a-f]+\+[0-9a-f]+| \?)+\n/); assert.equal(said.trim().split('\n').length, 1); } finally { await j.stop(); }
  });
  const reports = j => { try { return fs.readdirSync(j.at('data/jisr/crashes')).map(f => [f, fs.readFileSync(j.at('data/jisr/crashes', f), 'utf8')]); } catch { return []; } }, clean = text => assert.ok(!/\d{15}|secret-token|test@example/.test(text) && !text.toLowerCase().includes(os.homedir().toLowerCase()), text);
  test('a crash of Discord is written down with what helps, and nobody in it', async () => {
    const j = await start({ installed: true, pages: true, crash: true, plugins: ['no-track'] });
    try {
      const [name, text] = await until('the report', () => reports(j).find(([f]) => /discord/.test(f))); assert.match(name, /^\d{4}-\d\d-\d\dT\d\d-\d\d-\d\d discord\.txt$/); assert.match(text, /^Discord crashed/); assert.match(text, /Jisr: \d+\.\d+\.\d+ /); assert.match(text, /Jisr had in it: pages/); assert.match(text, /no-track \d/); clean(text);
      const env = await until('second start', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_UI && e; }); j.env.pid = env.pid; assert.equal(reports(j).length, 1);
    } finally { await j.stop(); }
  });
  const falling = async (how, body) => { const j = await start({ installed: true, fall: how, extra: { talk: '// @version 1\nconsole.error("user 123456789012345678 has secret-token");' } }); try { await body(j); } finally { await j.stop(); } };
  test('an error inside Jisr is written down, and it goes on', async () => falling('panic', async j => {
    const [, text] = await until('the report', () => reports(j).find(([, t]) => /Jisr's log/.test(t))); assert.match(text, /^Jisr ran into an error of its own/); assert.match(text, /Where: src.main\.rs:\d+/); assert.match(text, /What: a test fell for :id/); assert.match(text, /talk 1 \(added by the user\)/); clean(text.replaceAll('secret-token', '')); assert.ok((await j.panel('state')).version, 'still there'); await until('told', () => /Crash Logs/.test(fs.readFileSync(j.at('toasts'), 'utf8')));
  }));
  test('a Jisr that falls is written down at the next start', { skip: !windows && 'the journal has it' }, async () => falling('fault', async j => {
    await until('it fell', () => j.child.exitCode !== null || j.child.signalCode !== null, 9000); assert.deepEqual(reports(j), []); await j.again(true).then(e => (j.env.pid = e.pid));
    const [, text] = await until('the report', () => reports(j)[0]); assert.match(text, /^Jisr ended without a word the last time/); assert.match(text, /c0000005 jisr\+[0-9a-f]+/); assert.match(text, /\[talk\] error/); clean(text.replaceAll('secret-token', '')); process.kill(JSON.parse(fs.readFileSync(j.at('data/jisr/run/panel.json'))).pid);
  }));
  test('one that ends as it should leaves nothing', async () => { const j = await start({ installed: true }); try { process.kill(j.env.pid); await until('it ended', () => j.child.exitCode !== null, 12000); assert.deepEqual(reports(j), []); const mark = j.at(windows ? 'data/jisr/run/alive' : 'run/jisr/alive'); assert.ok(!fs.existsSync(mark) || !fs.readFileSync(mark, 'utf8'), `ended with ${j.child.exitCode}: ${j.output().slice(-400)}`); } finally { await j.stop(); } });
  test('one crash after another turns off one thing at a time', async () => {
    const j = await start({ installed: true, pages: true, crash: true, plugins: ['user-voice-show', 'voice-buttons', 'featherlight', 'no-track'] });
    try {
      const env = await until('without the pages', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_UI && e; }, 25000);
      const c = JSON.parse(fs.readFileSync(j.at('config/jisr/config.json'))); assert.ok(c.people_off_for && c.hover_off_for === c.people_off_for && c.looks_off_for === c.people_off_for && c.pages_off_for === c.people_off_for);
      const said = (await j.panel('state')).log.filter(l => /crashed/.test(l.text)).map(l => /UserVoiceShow|VoiceButtons|change it|settings pages/.exec(l.text)[0]); assert.deepEqual(said, ['UserVoiceShow', 'VoiceButtons', 'change it', 'settings pages']); j.env.pid = env.pid;
    } finally { await j.stop(); }
  });
  test('Discord comes back without what changes it, and keeps the rest', async () => {
    const j = await start({ installed: true, looks: true, crash: true, plugins: ['plain-folder-icon', 'no-track'] });
    try { const env = await until('second start', () => { const e = JSON.parse(fs.readFileSync(j.at('env.json'))); return !e.JISR_LOOKS && e; }); assert.ok(!(env.LD_PRELOAD ?? env.JISR_LOAD).includes('looks')); assert.ok(JSON.parse(fs.readFileSync(j.at('config/jisr/config.json'))).looks_off_for); assert.ok((await j.panel('state')).plugins.every(p => p.running)); j.env.pid = env.pid; } finally { await j.stop(); }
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
