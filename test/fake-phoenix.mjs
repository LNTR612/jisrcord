#!/usr/bin/env node
// Stands in for Phoenix: tells the test how it was started and stays open until told to stop.
import fs from 'node:fs';
process.title = "discord-phoenix";
const { HTTPS_PROXY, SSL_CERT_FILE, LD_PRELOAD, JISR_UI, JISR_LANGUAGE, JISR_LOOKS, JISR_THEMES, JISR_THEMES_ON } = process.env;
fs.writeFileSync(process.env.JISR_TEST_ENV + '.tmp', JSON.stringify({ HTTPS_PROXY, SSL_CERT_FILE, LD_PRELOAD, JISR_UI, JISR_LANGUAGE, JISR_LOOKS, JISR_THEMES, JISR_THEMES_ON, args: process.argv.slice(2), pid: process.pid }));
fs.renameSync(process.env.JISR_TEST_ENV + '.tmp', process.env.JISR_TEST_ENV);
if ((JISR_LOOKS || JISR_UI) && process.env.PATH.includes('crash')) process.kill(process.pid, 'SIGSEGV');
setInterval(() => {}, 1000);
