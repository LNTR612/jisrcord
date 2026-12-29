#!/usr/bin/env node
// Publishes dist/release to GitHub with the GitHub CLI. One release holds both systems, and Jisr looks only at the
// latest, so what this build has nothing of comes along from the release before.
//   node tools/publish.mjs [notes]
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import crypto from 'node:crypto'; import { execFileSync } from 'node:child_process';
const repo = process.env.JISR_REPO ?? 'LNTR612/jisrcord', dir = path.join(import.meta.dirname, '../dist/release'), file = path.join(dir, 'release.json');
const gh = (...a) => execFileSync('gh', a, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim(), sha = f => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const release = JSON.parse(fs.readFileSync(file));
if (Object.entries(release.sha256).some(([f, sum]) => sha(path.join(dir, f)) !== sum)) throw new Error('dist/release has changed since it was made. Run tools/release.mjs again');
// No path or name of whoever built it
const mine = os.userInfo().username; for (const f of fs.readdirSync(dir)) { const all = fs.readFileSync(path.join(dir, f)); for (const place of [`Users\\${mine}\\`, `Users/${mine}/`, `/home/${mine}/`]) if (all.includes(place) || all.includes(Buffer.from(place, 'utf16le'))) throw new Error(`${f} has the folder it was built in`); }
// The tag is on the commit this was built from, which has to be on GitHub already
const from = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8', cwd: import.meta.dirname }).trim(); gh('api', `repos/${repo}/commits/${from}`, '--jq', '.sha');
// The public one has a release for Windows alone, whose files are changed. release.json goes last: until then the old one counts
if (repo === 'LNTR612/jisrcord') {
  const tag = 'windows-beta', title = `Jisr ${(release.program ?? release.version)} Beta for Windows`, notes = process.argv[2], files = fs.readdirSync(dir).filter(f => f !== 'release.json').map(f => path.join(dir, f));
  if (JSON.parse(gh('release', 'list', '-R', repo, '--json', 'tagName')).some(r => r.tagName === tag)) {
    gh('release', 'upload', tag, '-R', repo, '--clobber', ...files); gh('release', 'upload', tag, '-R', repo, '--clobber', file);
    gh('api', '-X', 'PATCH', `repos/${repo}/git/refs/tags/${tag}`, '-f', `sha=${from}`, '-F', 'force=true'); console.log(gh('release', 'edit', tag, '-R', repo, '--title', title, ...(notes ? ['--notes', notes] : [])));
  } else console.log(gh('release', 'create', tag, '-R', repo, '--target', from, '--prerelease', '--latest=false', '--title', title, '--notes', notes ?? '', ...files, file));
  process.exit();
}
const before = JSON.parse(gh('release', 'list', '-R', repo, '--json', 'tagName,isLatest')).find(r => r.isLatest);
if (before) {
  const old = fs.mkdtempSync(path.join(os.tmpdir(), 'jisr-release-'));
  try {
    gh('release', 'download', before.tagName, '-R', repo, '-D', old); const was = JSON.parse(fs.readFileSync(path.join(old, 'release.json')));
    for (const f of fs.readdirSync(old)) if (!fs.existsSync(path.join(dir, f))) {
      if (was.sha256[f] && sha(path.join(old, f)) !== was.sha256[f]) throw new Error(`${f} in ${before.tagName} is damaged`);
      fs.copyFileSync(path.join(old, f), path.join(dir, f)); if (was.sha256[f]) release.sha256[f] = was.sha256[f]; console.log(`kept ${f} from ${before.tagName}`);
    }
    fs.writeFileSync(file, JSON.stringify(release, null, 1));
  } finally { fs.rmSync(old, { recursive: true, force: true }); }
}
const tag = `v${(release.program ?? release.version)}-${new Date(release.built * 1000).toISOString().replace(/\D/g, '').slice(0, 12)}`;
console.log(gh('release', 'create', tag, '-R', repo, '--target', from, '--latest', '--title', `Jisr ${(release.program ?? release.version)}`, '--notes', process.argv[2] ?? '', ...fs.readdirSync(dir).map(f => path.join(dir, f))));
