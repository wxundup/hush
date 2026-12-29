// Builds the signed installer and the file that tells every installed Hush about it.
//   npm run release              build only, into target/release/release
//   npm run release -- --publish build, push, and put it out on GitHub
import { execFileSync } from 'node:child_process'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path';
const REPO = 'wxundup/hush', publish = process.argv.includes('--publish'), home = os.homedir(), root = process.cwd();
const run = (cmd, args, env = {}) => execFileSync(cmd, args, { stdio: 'inherit', env: { ...process.env, ...env } });
const ask = (cmd, args) => execFileSync(cmd, args, { encoding: 'utf8' }).trim();
const stop = (why) => { console.error(`Stopped: ${why}`); process.exit(1); };

const version = fs.readFileSync('src-tauri/Cargo.toml', 'utf8').match(/^version = "(.+)"/m)[1], tag = `v${version}`;
const [, notes] = fs.readFileSync('CHANGELOG.md', 'utf8').split(/^## .+$/m); const top = fs.readFileSync('CHANGELOG.md', 'utf8').match(/^## (.+)$/m)[1].trim();
if (top !== version) stop(`CHANGELOG.md starts with ${top}, but src-tauri/Cargo.toml says ${version}.`);
const key = process.env.HUSH_KEY ?? path.join(home, '.tauri', 'hush.key'); if (!fs.existsSync(key)) stop(`the signing key ${key} is missing. Without it, no installed Hush accepts the update.`);
if (publish) {
  if (ask('git', ['status', '--porcelain'])) stop('there are uncommitted changes.');
  if (ask('git', ['branch', '--show-current']) !== 'main') stop('this is not the main branch.');
  if (ask('git', ['ls-remote', '--tags', 'origin', tag])) stop(`${tag} is already out. Raise the version first.`);
}

// Without these, the program would contain this PC's folder names, and with them the Windows user name.
const map = [[path.join(home, '.cargo'), 'cargo'], [path.join(home, '.rustup'), 'rustup'], [root, 'hush']].map(([a, b]) => `--remap-path-prefix=${a}=${b}`);
const deck = 'src-tauri/resources/app.hush.mic.streamDeckPlugin', before = fs.readFileSync(deck);
run(process.execPath, ['node_modules/@tauri-apps/cli/tauri.js', 'build', '--config', JSON.stringify({ bundle: { createUpdaterArtifacts: true } })],
  { CARGO_ENCODED_RUSTFLAGS: map.join('\x1f'), CFLAGS: `/d1trimfile:${path.join(home, '.cargo', 'registry', 'src')}\\`, TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.HUSH_KEY_PASSWORD ?? '' });
fs.writeFileSync(deck, before); // Packing it again only changes the dates inside.
if (fs.readFileSync('target/release/hush.exe').toString('latin1').toLowerCase().includes(home.toLowerCase())) stop('the program contains this PC\'s user folder. Run "cargo clean --release -p opusic-sys" and try again.');

const out = 'target/release/release'; fs.rmSync(out, { recursive: true, force: true }); fs.mkdirSync(out);
const built = `target/release/bundle/nsis/Hush_${version}_x64-setup.exe`, setup = `${out}/Hush-Setup.exe`; fs.copyFileSync(built, setup);
const lines = notes.trim();
fs.writeFileSync(`${out}/latest.json`, JSON.stringify({ version, notes: lines, pub_date: new Date().toISOString(), platforms: { 'windows-x86_64': { signature: fs.readFileSync(`${built}.sig`, 'utf8'), url: `https://github.com/${REPO}/releases/download/${tag}/Hush-Setup.exe` } } }, null, 2));
const sum = ask('certutil', ['-hashfile', path.resolve(setup), 'SHA256']).split('\n')[1].trim();
fs.writeFileSync(`${out}/notes.md`, `${lines}\n\n## Install\n\nDownload \`Hush-Setup.exe\` below and run it. You need 64-bit Windows 11. The installer is not code signed, so Windows SmartScreen warns about it: choose **More info**, then **Run anyway**. If you already have Hush 0.2.0 or newer, it updates itself.\n\nSHA-256: \`${sum}\`\n`);
console.log(`Built ${path.resolve(setup)}`);
if (publish) { run('git', ['push', 'origin', 'main']); run('gh', ['release', 'create', tag, setup, `${out}/latest.json`, '-R', REPO, '--target', ask('git', ['rev-parse', 'HEAD']), '--title', `Hush ${version}`, '--notes-file', `${out}/notes.md`]); }
