// What plugins people write can call: the rules for all of them, more places for buttons, `/` commands, and the modules in api/.
import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs'; import path from 'node:path';
import { start, until, sleep } from './harness.mjs'; import { ME, FRIEND, GUILD, TEXT, VOICE } from './discord.mjs';
const root = path.join(import.meta.dirname, '..'), P = { installed: true, pages: true };
const run = (name, options, body) => test(name, { concurrency: true }, async () => { const j = await start({ ...P, ...options }); try { const g = await j.gateway(); await j.api('GET', '/users/@me'); await sleep(150); await body(j, g); } catch (e) { console.error(j.output().slice(-1500)); throw e; } finally { await j.stop(); } });
const said = async (j, id) => (await j.panel('state')).log.filter(l => l.plugin === id).map(l => `${l.level} ${l.text}`), hear = (g, id = '50', content = 'hi there') => g.server.dispatch('MESSAGE_CREATE', { id, channel_id: TEXT, guild_id: GUILD, type: 0, flags: 0, author: FRIEND, content, attachments: [], embeds: [] });
const rss = pid => +/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${pid}/status`, 'utf8'))[1] / 1024, open = pid => fs.readdirSync(`/proc/${pid}/fd`).length;

run('every plugin says in the log when it starts and stops', { plugins: ['voice-log', 'blacklist'] }, async j => {
  for (const id of ['voice-log', 'blacklist']) assert.match((await said(j, id))[0], /^info Started \d+\.\d+\.\d+ · /);
  await j.panel('toggle', { id: 'blacklist', on: false }); await until('stopped', async () => (await said(j, 'blacklist')).at(-1) === 'info Stopped');
});
run('blacklist is empty after a start, and what it put on people comes off', { plugins: ['blacklist'], storage: { blacklist: { entries: [{ guild: GUILD, channel: VOICE, user: FRIEND.id, name: 'Friend', did: { mute: true, deaf: false } }] } } }, async (j, g) => {
  assert.ok((await said(j, 'blacklist')).some(l => /Emptied at start: Friend/.test(l))); g.server.dispatch('VOICE_STATE_UPDATE', { user_id: FRIEND.id, guild_id: GUILD, channel_id: VOICE, session_id: 'f', self_mute: false, self_deaf: false, mute: true, deaf: false });
  const p = await until('unmuted', () => j.server.requests.find(r => r.method === 'PATCH')); assert.deepEqual(p.body, { mute: false }); await sleep(150); assert.equal(j.server.requests.filter(r => r.method === 'PATCH').length, 1, 'and nobody was kicked');
});
test('turning plugins off and on again leaves nothing behind', { concurrency: true }, async () => {
  const ids = ['blacklist', 'voice-log', 'message-logger', 'voice-chat-utils', 'dontcntrolme', 'review-db', 'member-count', 'voice-goblin'].filter(id => fs.existsSync(path.join(root, 'plugins', id + '.js'))), db = "// @version 1\n// @permissions db gateway\njisr.plugin({ async start() { await jisr.db.exec('CREATE TABLE IF NOT EXISTS t (a)'); setInterval(() => {}, 50); }, events: {} });";
  const j = await start({ ...P, plugins: ids, extra: { keeper: db } }); try {
    await j.gateway(); const pid = j.child.pid, round = async () => { for (const on of [false, true]) await Promise.all([...ids, 'keeper'].map(id => j.panel('toggle', { id, on }))); await j.panel('state'); };
    for (let i = 0; i < 8; i++) await round(); await sleep(300); const memory = rss(pid), files = open(pid);
    for (let i = 0; i < 40; i++) await round(); await sleep(300); const grew = rss(pid) - memory; console.log(`40 times off and on, ${ids.length + 1} plugins: ${grew.toFixed(1)} MB more, ${open(pid) - files} files more`);
    assert.ok(grew < 12, `${grew} MB more`); assert.ok(open(pid) - files <= 3, 'files stay open'); assert.deepEqual((await j.panel('state')).plugins.filter(p => p.on && !p.running).map(p => p.id), []);
  } finally { await j.stop(); } });
test('no plugin is written for one system', () => {
  for (const d of ['plugins', 'dist/equicord', 'dist/equicord2']) for (const f of fs.readdirSync(path.join(root, d)).filter(f => f.endsWith('.js'))) assert.doesNotMatch(fs.readFileSync(path.join(root, d, f), 'utf8').replace(/^\s*\/\/.*$/gm, ''), /["'`](?:\/(?:usr|home|proc|etc|tmp)\/|[A-Z]:\\\\|HKEY_)/, f);
});

test('api/ is whole: every file is put in, and the guide names each', () => {
  const rust = fs.readFileSync(path.join(root, 'src/plugins.rs'), 'utf8'), guide = fs.readFileSync(path.join(root, 'api/README.md'), 'utf8');
  for (const f of fs.readdirSync(path.join(root, 'api')).filter(f => f !== 'README.md')) { assert.ok(rust.includes(`"../api/${f}"`), f + ' is put in'); assert.ok(guide.includes(`(${f})`), f + ' is in the guide'); assert.doesNotMatch(fs.readFileSync(path.join(root, 'api', f), 'utf8'), /vencord|equicord/i, f); }
});

const maker = `// @version 1.0.0\n// @permissions gateway rest
jisr.plugin({ history: true,
  settings: { go: { type: "button", title: "Clean up", label: "Clean", danger: true, onPress: () => jisr.toast("cleaned") }, on: { type: "switch", title: "On", default: true } },
  buttons: [{ id: "bar", place: "message-bar", label: "Pin it", icon: jisr.assets.icon("Pin"), visible: ({ message }) => message !== "51", onPress: ({ message }) => jisr.toast("bar " + message) },
    { id: "mic", place: "account", label: "Red", icon: jisr.assets.icon("ghost"), color: "#ff0000", onPress() {} }, { id: "chat", place: "composer", label: "Chat", icon: "Star", color: () => "danger", onPress() {} }],
  commands: [{ slash: true, name: "roll", description: "Rolls", options: [{ name: "sides", description: "How many", type: "integer", required: true, choices: [{ name: "six", value: 6 }] }, { name: "who", type: "user" }], run: ({ sides, who }) => (who ? { send: "for " + who + " of " + sides } : "you got " + sides) },
    { slash: true, name: "broken", description: "x", run() { throw new Error("no dice"); } }, { name: "old", description: "typed", run: () => "old one" }],
});
console.log(jisr.os, jisr.assets.image("logo"), jisr.assets.list().icons.length > 500);
try { jisr.assets.icon("MyOwnThing"); } catch (e) { console.log(e.message); }`;
run('buttons over messages, in settings, in colour, and commands in the / list', { extra: { maker, sneaky: '// @version 1\njisr.plugin({ buttons: [{ id: "a", place: "account", icon: "<svg><path d=\\"M0 0\\"/></svg>", onPress() {} }] });' } }, async (j, g) => {
  hear(g); hear(g, '51'); const b = await until('buttons', async () => { const b = await j.panel('buttons', {}); return b.buttons.length > 2 && b; }), of = id => b.buttons.find(x => x.id === id), toast = async re => until('toast ' + re, async () => { if (re.test(j.toasts())) return true; return (await j.panel('buttons', {})).toasts.some(t => re.test(t.text ?? '')); });
  assert.deepEqual([of('bar').place, of('bar').icon, of('bar').ask, of('mic').color, of('chat').color], ['message-bar', 'Pin', true, '#ff0000', 'danger']); assert.match(of('mic').icon, /^<svg/, "Jisr's own drawing may be used");
  const at = message => ({ channel: TEXT, message }); assert.equal((await j.panel('belongs', { plugin: 'maker', button: 'bar', target: at('50') })).yes, true); assert.equal((await j.panel('belongs', { plugin: 'maker', button: 'bar', target: at('51') })).yes, false);
  await j.panel('press', { plugin: 'maker', button: 'bar', target: at('50') }); await toast(/bar 50/); await j.panel('setting', { id: 'maker', key: 'go', value: true }); await toast(/cleaned/);
  assert.deepEqual(b.slash.map(s => s.name), ['roll', 'broken']); assert.deepEqual(b.slash[0].options.map(o => [o.name, o.type, o.required]), [['sides', 4, true], ['who', 6, false]]);
  const type = (name, args) => j.panel('slash', { name, args, channel: TEXT }); assert.equal((await type('roll', [{ name: 'sides', value: 6 }])).send, null); await g.wait('MESSAGE_CREATE', d => d.flags === 64 && d.content.includes('you got 6'));
  assert.equal((await type('roll', [{ name: 'sides', value: 6 }, { name: 'who', value: FRIEND.id }])).send, `for ${FRIEND.id} of 6`); assert.equal((await type('broken', [])).send, null); await g.wait('MESSAGE_CREATE', d => d.flags === 64 && d.content.includes('no dice'));
  const log = await said(j, 'maker'); assert.ok(log.some(l => /info (linux|windows) https:\/\/discord\.com\/jisr\/assets\/logo\.png true/.test(l)), log.join('\n')); assert.ok(log.some(l => /Jisr has no icon called MyOwnThing/.test(l)));
  assert.match((await j.panel('state')).plugins.find(p => p.id === 'sneaky').error, /can't bring its own icon/); const logo = await j.load('discord.com', '/jisr/assets/logo.png'); assert.equal(Buffer.from(logo.body ?? logo).includes('PNG'), true);
});

const modules = `// @version 1.0.0\n// @runtime api\n// @permissions gateway messages rest themes
const { Badges, ChatButtons, Commands, ContextMenu, DataStore, MemberListDecorators, MessageAccessories, MessageDecorations, MessageEvents, MessagePopover, MessageUpdater, Notices, Notifications, PluginManager, ServerList, Settings, Styles, Themes, Assets } = api;
const settings = Settings.definePluginSettings({ word: { type: api.OptionType.STRING, description: "The word", default: "magic" }, loud: { type: api.OptionType.BOOLEAN, description: "Loud", default: false } });
const badge = { description: "Tester", iconSrc: Assets.image("logo"), position: Badges.BadgePosition.START };
definePlugin({ name: "Names", description: "All of them", settings,
  commands: [{ name: "shout", description: "Shouts", options: [Commands.RequiredMessageOption], execute: (args) => ({ content: Commands.findOption(args, "message", "").toUpperCase() }) }],
  async start() {
    Badges.addProfileBadge(badge);
    ChatButtons.addChatBarButton("names", () => ({ tooltip: "Names", onClick: () => Notifications.showNotification({ title: "Chat", body: "pressed" }), color: "#00ff00" }), "Star");
    Commands.registerCommand({ name: "echo two", description: "Says it", execute: (_, ctx) => Commands.sendBotMessage(ctx.channel.id, { content: "only you" }) });
    Commands.registerCommand({ name: "deck", description: "Cards", options: [{ name: "draw", description: "One", type: 1, options: [] }], execute: (args) => ({ content: "deck " + args[0].name }) });
    ContextMenu.addContextMenuPatch("user-context", (children, { userId }) => void children.push({ id: "hey", label: "Say hey", onClick: () => console.log("hey", userId) }));
    ContextMenu.addGlobalContextMenuPatch((nav, children) => void children.push({ id: "all", label: "Everywhere", onClick: () => console.log("in", nav) }));
    MemberListDecorators.addMemberListDecorator("n", () => ({ type: "text", text: "member" })); MessageDecorations.addMessageDecoration("n", () => ({ type: "text", text: "beside" })); MessageAccessories.addMessageAccessory("n", ({ message }) => ({ type: "text", text: "under " + message.content }));
    this.pre = MessageEvents.addMessagePreSendListener((_, m) => { if (m.content === "stop") return { cancel: true }; m.content = m.content.replace("word", settings.store.word); });
    MessageEvents.addMessageClickListener(() => {});
    MessagePopover.addMessagePopoverButton("n", (m) => (m.content === "skip" ? null : { label: "Upper", icon: "Star", onClick: () => MessageUpdater.updateMessage(m.channel_id, m.id, { content: m.content.toUpperCase() }) }), "Star");
    ServerList.addServerListElement(ServerList.ServerListRenderPosition.Above, () => ({ label: "Above", icon: "Star", onClick() {} }));
    Notices.showNotice("Look here", "OK", () => Notices.popNotice()); await DataStore.set("k", { n: 1 }); await DataStore.update("k", (o) => ({ n: o.n + 1 }));
    Styles.enableStyle({ name: "mine", css: ":root { --bg-primary: #123456; }" }); Themes.addThemeChangeListener(() => console.log("themes changed")); Themes.saveTheme("night", "/* mine */");
    console.log(JSON.stringify([(await DataStore.get("k")).n, Styles.isStyleEnabled("mine"), PluginManager.isPluginEnabled("voice-log"), PluginManager.isPluginEnabled("blacklist"), PluginManager.startPlugin("blacklist"), Themes.getThemesList().map((t) => t.name), Styles.classNameFactory("vc-")("a", { b: true, c: false })]));
    try { Themes.deleteTheme("theirs"); Themes.saveTheme("../../x", "y"); } catch (e) { console.log("no: " + e.message); }
  },
  stop() { Badges.removeProfileBadge(badge); MessageEvents.removeMessagePreSendListener(this.pre); } });`;
run('the modules in api/', { plugins: ['voice-log'], extra: { names: modules }, files: { 'config/jisr/themes/theirs.css': '/* theirs */' } }, async (j, g) => {
  const all = [], more = async () => { const b = await j.panel('buttons', {}); all.push(...b.toasts); return b; }; hear(g, '60', 'hello'); const at = { channel: TEXT, message: '60' };
  const b = await until('its buttons', async () => { const b = await more(); return b.buttons.some(x => x.id === 'bar-n') && b; }), state = await j.panel('state'), me = state.plugins.find(p => p.id === 'names'); assert.equal(me.error, null); assert.deepEqual(Object.keys(me.settings), ['word', 'loud']);
  const log = await said(j, 'names'), facts = JSON.parse(log.find(l => l.startsWith('info [')).slice(5)); assert.deepEqual(facts, [2, true, true, false, false, ['names-night', 'theirs'], 'vc-a vc-b']); assert.ok(log.some(l => /no: a theme's name/.test(l))); assert.ok(log.some(l => /^warn MessageEvents.addMessageClickListener has no match/.test(l))); assert.equal(fs.readFileSync(j.at('config/jisr/themes/theirs.css'), 'utf8'), '/* theirs */');
  assert.deepEqual(b.slash.map(s => s.name).sort(), ['deck-draw', 'echo-two', 'shout']); const type = (name, args = []) => j.panel('slash', { name, args, channel: TEXT }); assert.equal((await type('shout', [{ name: 'message', value: 'hey' }])).send, 'HEY'); assert.equal((await type('deck-draw')).send, 'deck draw'); await type('echo-two'); await g.wait('MESSAGE_CREATE', d => d.flags === 64 && /only you/.test(d.content));
  const chat = b.buttons.find(x => x.place === 'composer'); assert.deepEqual([chat.label, chat.color], ['Names', '#00ff00']); assert.ok(b.buttons.some(x => x.place === 'servers' && x.label === 'Above')); assert.deepEqual(b.draws.slice().sort(), ['member', 'message', 'name']);
  await j.panel('press', { plugin: 'names', button: chat.id }); await until('told', async () => (await more(), all.some(t => /pressed/.test(t.text ?? '')) || /pressed/.test(j.toasts())));
  await j.panel('press', { plugin: 'names', button: 'bar-n', target: at }); await g.wait('MESSAGE_UPDATE', d => d.id === '60' && d.content === 'HELLO');
  const menu = { user: FRIEND.id }, row = await j.panel('belongs', { plugin: 'names', button: 'user-menu', target: menu }); assert.deepEqual(row.row.items.map(i => i.label), ['Say hey', 'Everywhere']); await j.panel('press', { plugin: 'names', button: 'user-menu', target: menu, item: 'hey' }); await until('hey', async () => (await said(j, 'names')).some(l => l === `info hey ${FRIEND.id}`));
  const post = async content => { await j.api('POST', `/channels/${TEXT}/messages`, { content, nonce: '1' }); return j.server.requests.filter(r => r.method === 'POST' && r.path.endsWith('/messages')).map(r => r.body.content); }; assert.equal((await post('the word')).at(-1), 'the magic'); assert.ok(!(await post('stop')).includes('stop'));
  await more(); assert.ok(all.some(t => /--bg-primary: #123456/.test(t.css ?? '')), 'its style'); assert.ok(JSON.stringify(all).includes('Look here'), 'its notice');
  fs.writeFileSync(j.at('config/jisr/themes/new.css'), '/**/'); await until('heard', async () => (await said(j, 'names')).some(l => /themes changed/.test(l)), 8000);
  await j.panel('toggle', { id: 'names', on: false }); await until('style off', async () => (await more(), all.filter(t => 'css' in t && t.css !== null).at(-1)?.css === '')); assert.deepEqual((await j.panel('buttons', {})).slash, []);
});
