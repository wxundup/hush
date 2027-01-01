// Draws the button pictures from the app's own icons and colors, then packs the plugin for Hush to install.
import fs from 'node:fs'; import { execFileSync } from 'node:child_process'; import { fileURLToPath } from 'node:url';
process.chdir(fileURLToPath(new URL('.', import.meta.url)));
const dir = 'app.hush.mic.sdPlugin', img = `${dir}/img`; fs.mkdirSync(img, { recursive: true });
const icon = (n) => fs.readFileSync(`../node_modules/@phosphor-icons/core/assets/fill/${n}-fill.svg`, 'utf8').match(/<path.*\/>/)[0];
const INK = '#ebedf0', SOFT = '#8b9098', VOICE = '#ecad63', BAD = '#f0837a', BG = '#141619';
const key = (file, name, color, bg = BG, low = false) => fs.writeFileSync(`${img}/${file}.svg`, `<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144"><rect width="144" height="144" fill="${bg}"/><g fill="${color}" transform="translate(${low ? '44 14' : '36 36'}) scale(${low ? 0.21875 : 0.28125})">${icon(name)}</g></svg>`);
const list = (file, name) => fs.writeFileSync(`${img}/${file}.svg`, `<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 256 256" fill="#ffffff">${icon(name)}</svg>`);
const one = (id, Name, Tooltip, off, on = off, colors = [INK, VOICE], names = ['Off', 'On'], more = {}) => {
  const named = more.PropertyInspectorPath !== undefined;
  key(`${id}-0`, off, colors[0], BG, named); key(`${id}-1`, on, colors[1], BG, named); key(`${id}-closed`, off, '#4a4e54', BG, named); list(`${id}-list`, on);
  const state = (i) => ({ Image: `img/${id}-${i}`, Name: names[i], TitleAlignment: named ? 'bottom' : 'middle', ShowTitle: true, FontSize: 11 });
  return { UUID: `app.hush.mic.${id}`, Name, Tooltip, Icon: `img/${id}-list`, Controllers: ['Keypad'], DisableAutomaticStates: true, States: names.length ? [state(0), state(1)] : [{ ...state(0), Name: undefined }], ...more };
};
const pick = { PropertyInspectorPath: 'ui/pick.html' };
const actions = [
  one('mute', 'Mute', 'Mutes your mic everywhere', 'microphone', 'microphone-slash', [VOICE, BAD], ['Live', 'Muted']),
  one('talk', 'Hold to talk or mute', 'Talks while held in push to talk. Mutes while held in the other modes', 'chat-circle-slash', 'chat-circle-dots', [SOFT, VOICE], ['Quiet', 'Talking'], { SupportedInMultiActions: false }),
  one('voice', 'Voice changer', 'Switches your changed voice on or off', 'mask-happy'),
  one('clean', 'Clean my mic', 'Switches all of Hush on or off', 'waveform-slash', 'waveform', [SOFT, VOICE]),
  one('preset', 'Preset', 'Switches to a preset', 'sliders-horizontal', 'sliders-horizontal', [INK, VOICE], ['Not in use', 'In use'], pick),
  one('sound', 'Play a sound', 'Plays a soundboard sound. Press again to stop it', 'speaker-high', 'stop-circle', [INK, VOICE], ['Stopped', 'Playing'], pick),
  one('stopsounds', 'Stop all sounds', 'Stops every sound that is playing', 'stop', 'stop', [INK, INK], []),
  one('replay', 'Save last 30 seconds', 'Saves what others just heard from you', 'clock-counter-clockwise', 'clock-counter-clockwise', [INK, INK], []),
  one('record', 'Record', 'Starts or stops recording your clean voice to a file', 'record', 'stop-circle', [INK, BAD], ['Stopped', 'Recording']),
  one('cover', 'Cover my camera', 'Switches the real camera off and shows a dark card', 'video-camera', 'video-camera-slash', [VOICE, BAD], ['Camera on', 'Covered']),
  one('look', 'Camera look', 'Switches everything Hush does to your picture on or off', 'sparkle', 'sparkle', [SOFT, VOICE]),
  one('blur', 'Background blur', 'Switches the background blur on or off', 'aperture', 'aperture', [SOFT, VOICE]),
  one('lookpreset', 'Camera preset', 'Switches to a camera preset', 'camera', 'camera', [INK, VOICE], ['Not in use', 'In use'], pick),
];
list('category', 'waveform');
fs.copyFileSync('../src-tauri/icons/128x128@2x.png', `${img}/plugin.png`); fs.copyFileSync('../src-tauri/icons/icon.png', `${img}/plugin@2x.png`);
const version = fs.readFileSync('../src-tauri/Cargo.toml', 'utf8').match(/^version = "(.+)"/m)[1];
fs.writeFileSync(`${dir}/manifest.json`, JSON.stringify({
  $schema: 'https://schemas.elgato.com/streamdeck/plugins/manifest.json', UUID: 'app.hush.mic', Name: 'Hush', Version: `${version}.0`, Author: 'Hush', Description: 'Mute, push to talk, voices, presets, sounds and your camera from Hush.',
  Icon: 'img/plugin', Category: 'Hush', CategoryIcon: 'img/category', CodePath: 'plugin.js', SDKVersion: 3, Software: { MinimumVersion: '7.1' }, Nodejs: { Version: '24' }, OS: [{ Platform: 'windows', MinimumVersion: '10' }], Actions: actions,
}, null, 2));
const cli = fileURLToPath(new URL('../node_modules/@elgato/cli/bin/streamdeck.mjs', import.meta.url));
fs.mkdirSync('../src-tauri/resources', { recursive: true });
console.log(execFileSync(process.execPath, [cli, 'pack', dir, '--output', '../src-tauri/resources', '--force', '--no-update-check', '--no-file-list'], { encoding: 'utf8' }));
