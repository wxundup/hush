// Stream Deck buttons for Hush. Talks to Hush over a pipe that only this PC can reach.
const net = require('node:net'), fs = require('node:fs'), path = require('node:path');
const arg = (n) => process.argv[process.argv.indexOf(n) + 1];
const PIPE = process.env.HUSH_PIPE || '\\\\.\\pipe\\hush-control';
const deck = new WebSocket(`ws://127.0.0.1:${arg('-port')}`);
const send = (event, context, payload) => { if (deck.readyState === 1) deck.send(JSON.stringify({ event, context, payload })); };
const kind = (action) => action.split('.').pop();

/** Buttons where you pick one from a list, and the list Hush sends for them. */
const listed = { sound: 'sounds', preset: 'presets', lookpreset: 'looks' }, names = { stopsounds: 'stopSounds', lookpreset: 'lookPreset' };
const buttons = new Map(); let hush = null, state = null, asked = null, buffer = '';
const lit = {
  mute: () => state.mute, clean: () => state.clean, voice: () => state.voice, record: () => state.recording,
  talk: () => !state.mute && !state.held, sound: (s) => state.playing.includes(s.id), preset: (s) => state.preset === s.id,
  cover: () => state.cover, look: () => state.look, blur: () => state.blur, lookpreset: (s) => state.lookPreset === s.id,
};
const closed = (k) => `data:image/svg+xml;base64,${fs.readFileSync(path.join(__dirname, 'img', `${k}-closed.svg`)).toString('base64')}`;

function draw(context) {
  const b = buttons.get(context); if (!b) return;
  const set = (key, value, tell) => { if (b.shown[key] !== value) { b.shown[key] = value; tell(); } };
  set('open', !!state, () => send('setImage', context, state ? {} : { image: closed(b.kind) }));
  if (!state) return;
  if (lit[b.kind]) { const v = lit[b.kind](b.settings) ? 1 : 0; set('state', v, () => send('setState', context, { state: v })); }
  if (listed[b.kind]) {
    const name = (state[listed[b.kind]] ?? []).find((x) => x.id === b.settings.id)?.name ?? (b.settings.id ? 'Gone' : 'Pick one');
    set('title', name, () => send('setTitle', context, { title: wrap(name) }));
  }
}
/** Keys fit about nine letters a line. */
function wrap(t) { const out = ['']; for (const w of t.split(/\s+/)) { const l = out[out.length - 1]; if (l && (l + ' ' + w).length > 9) out.push(w); else out[out.length - 1] = l ? `${l} ${w}` : w; } return out.slice(0, 3).map((l) => (l.length > 10 ? l.slice(0, 9) + '\u2026' : l)).join('\n'); }
const drawAll = () => { for (const c of buttons.keys()) draw(c); };
function lists(context) { const b = buttons.get(context); if (b) send('sendToPropertyInspector', context, { open: !!state, options: state?.[listed[b.kind]] ?? [] }); }
let inspected = null;

function join() {
  buffer = ''; const pipe = net.connect(PIPE);
  pipe.setEncoding('utf8');
  pipe.on('connect', () => (hush = pipe));
  pipe.on('data', (d) => {
    buffer += d; const lines = buffer.split('\n'); buffer = lines.pop();
    for (const l of lines) {
      let m; try { m = JSON.parse(l); } catch { continue; }
      if (m.error || m.done) { if (asked) send(m.error ? 'showAlert' : 'showOk', asked); asked = null; } else { state = m; drawAll(); if (inspected) lists(inspected); }
    }
  });
  pipe.on('error', () => {});
  pipe.on('close', () => { hush = null; if (state) { state = null; drawAll(); if (inspected) lists(inspected); } setTimeout(join, 2000); });
}

function press(context, b, desired) {
  if (!hush) return send('showAlert', context);
  if (listed[b.kind] && !b.settings.id) return send('showAlert', context);
  // Inside a multi action you choose the state you want, so do nothing when it is already there.
  if (desired !== undefined && lit[b.kind] && state && +!!lit[b.kind](b.settings) === desired) return;
  asked = context;
  hush.write(JSON.stringify({ act: names[b.kind] ?? b.kind, id: b.kind === 'talk' ? 'down' : (b.settings.id ?? '') }) + '\n');
  if (b.kind === 'talk') b.down = true;
}
function release(b) {
  if (!b?.down) return; b.down = false;
  if (![...buttons.values()].some((o) => o.down)) hush?.write('{"act":"talk","id":"up"}\n');
}

deck.onopen = () => { deck.send(JSON.stringify({ event: arg('-registerEvent'), uuid: arg('-pluginUUID') })); join(); };
deck.onclose = () => process.exit(0);
deck.onmessage = ({ data }) => {
  const { event, action, context, payload = {} } = JSON.parse(data); const b = buttons.get(context);
  if (event === 'willAppear') { buttons.set(context, { kind: kind(action), settings: payload.settings ?? {}, shown: {} }); draw(context); }
  else if (event === 'willDisappear') { release(b); buttons.delete(context); }
  else if (event === 'didReceiveSettings' && b) { b.settings = payload.settings ?? {}; draw(context); }
  else if (event === 'keyDown' && b) press(context, b, payload.isInMultiAction ? payload.userDesiredState : undefined);
  else if (event === 'keyUp' && b) {
    release(b);
    // Stream Deck may flip the picture by itself after a press, so show the real state again.
    b.shown.state = undefined; if (state) draw(context);
  }
  else if (event === 'propertyInspectorDidAppear') { inspected = context; lists(context); }
  else if (event === 'propertyInspectorDidDisappear') inspected = null;
};
