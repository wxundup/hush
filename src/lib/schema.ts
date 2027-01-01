import type { Readings } from './types';

export type Param =
  | { key: string; label: string; help: string; min: number; max: number; step: number; unit: string; percent?: boolean; log?: boolean }
  | { key: string; label: string; help: string; options: { value: string; label: string }[] }
  | { key: string; label: string; help: string; toggle: true };
export type Feature = {
  id: string; group: string; name: string; icon: string; about: string; words: string;
  /** Setting shown right in the list. */
  main: string | null; always?: boolean; view: 'spectrum' | 'trace' | 'eq' | 'pitch' | 'none'; trace?: string; /** Ready-made combinations, one click each. */ picks?: { label: string; set: Record<string, number> }[]; reading: (r: Readings) => string; params: Param[];
};

const pct = (key: string, label: string, help: string): Param => ({ key, label, help, min: 0, max: 1, step: 0.01, unit: '%', percent: true });
const num = (key: string, label: string, help: string, min: number, max: number, step: number, unit: string, log = false): Param => ({ key, label, help, min, max, step, unit, log });
const NOTES = ['C', 'C\u266f', 'D', 'D\u266f', 'E', 'F', 'F\u266f', 'G', 'G\u266f', 'A', 'A\u266f', 'B'], KEYS = ['c', 'cs', 'd', 'ds', 'e', 'f', 'fs', 'g', 'gs', 'a', 'as', 'b'];
export const note = (hz: number) => NOTES[((Math.round(69 + 12 * Math.log2(hz / 440)) % 12) + 12) % 12];
export const signed = (v: number) => (Math.abs(v) < 0.5 ? '0 dB' : `${v > 0 ? '+' : '\u2212'}${Math.abs(v).toFixed(0)} dB`);
const cut = (v: number) => (v < -0.5 ? signed(v) : '');

export const groups = ['Clean up', 'Level', 'Tone', 'Change your voice'];
export const features: Feature[] = [
  { id: 'voice', group: 'Change your voice', name: 'Voice changer', icon: 'mask-happy', main: 'pitch', view: 'pitch',
    about: 'Makes you sound deeper or higher and still like a real person.', words: 'pitch deep deeper low high higher tone formant gender male female man woman girl boy child giant monster anonymous disguise morph modulator semitone',
    reading: (r) => (r.pitchOut > 0 ? `${r.pitchOut.toFixed(0)} Hz` : ''),
    picks: [
      { label: 'A bit deeper', set: { pitch: -2, size: 0, lively: 1 } }, { label: 'Deep', set: { pitch: -5, size: 0, lively: 1 } }, { label: 'Giant', set: { pitch: -8, size: -2.5, lively: 0.9 } },
      { label: 'A bit higher', set: { pitch: 2, size: 0, lively: 1 } }, { label: 'High', set: { pitch: 6, size: 0, lively: 1.1 } }, { label: 'Tiny', set: { pitch: 9, size: 2.5, lively: 1.1 } },
    ],
    params: [
      num('pitch', 'Pitch', 'Body size follows by itself, the way it does between real people. Up to about 6 either way sounds most natural.', -12, 12, 0.5, 'st'),
      num('size', 'Body size', 'Lower sounds like a bigger person, higher like a smaller one, at the same pitch.', -6, 6, 0.5, 'st'),
      { key: 'lively', label: 'Liveliness', help: 'How much your voice rises and falls. 0% is a flat drone, 100% is how you talk.', min: 0, max: 2, step: 0.05, unit: '%', percent: true },
    ] },
  { id: 'inTune', group: 'Change your voice', name: 'Sing in tune', icon: 'music-notes', main: 'amount', view: 'pitch',
    about: 'Pulls each note you sing to the nearest right one.', words: 'autotune auto-tune auto tune pitch correction singing karaoke note key scale t-pain vocal',
    reading: (r) => (r.pitchOut > 0 ? note(r.pitchOut) : ''),
    params: [
      pct('amount', 'Amount', 'At 100% every note lands exactly.'),
      num('speed', 'Snap time', 'Low gives the hard, robotic pop effect. High keeps your slides and vibrato.', 1, 300, 1, 'ms', true),
      { key: 'scale', label: 'Notes', help: 'Major and minor only use the notes that fit the song.', options: [{ value: 'all', label: 'All' }, { value: 'major', label: 'Major' }, { value: 'minor', label: 'Minor' }] },
      { key: 'key', label: 'Key', help: 'The key of the song. Only matters for major and minor.', options: NOTES.map((n, i) => ({ value: KEYS[i], label: n })) },
    ] },
  { id: 'effect', group: 'Change your voice', name: 'Effect', icon: 'radio', main: 'kind', view: 'none',
    about: 'Puts your voice on a phone line, a walkie-talkie, in a big hall, or in a machine.', words: 'phone telephone radio walkie talkie hall reverb echo cave church robot fun voice effects filter',
    reading: () => '',
    params: [{ key: 'kind', label: 'Sounds like', help: '', options: [{ value: 'phone', label: 'Phone' }, { value: 'radio', label: 'Radio' }, { value: 'hall', label: 'Hall' }, { value: 'robot', label: 'Robot' }] }, pct('amount', 'Amount', 'Mixes the effect with your normal voice.')] },

  { id: 'noise', group: 'Clean up', name: 'Background noise', icon: 'fan', main: 'amount', view: 'spectrum', trace: 'noise',
    about: 'Removes fans, keyboards, traffic and everything else that is not a voice.', words: 'noise reduction suppression denoise ai fan keyboard typing hiss ambient quality model cpu delay latency fast light best',
    reading: (r) => (r.loading ? 'Loading' : cut(r.noise)),
    params: [
      pct('amount', 'Amount', 'At 100% nothing of the original stays underneath. Lower it if quiet words lose their edges.'),
      { key: 'engine', label: 'Quality', help: 'Best sounds cleanest. Light uses less than half the processor time. Fast adds 40 ms less delay but removes less.', options: [{ value: 'best', label: 'Best' }, { value: 'light', label: 'Light' }, { value: 'fast', label: 'Fast' }] },
    ] },
  { id: 'room', group: 'Clean up', name: 'Room echo', icon: 'house-line', main: 'amount', view: 'trace', trace: 'room',
    about: 'Learns how your room smears sound and takes the echo back out.', words: 'reverb dereverb echo hall bathroom empty room acoustic',
    reading: (r) => cut(r.room),
    params: [
      pct('amount', 'Amount', 'Up to 60% keeps your voice intact. Above that, gaps get drier and your voice slightly thinner.'),
      num('decay', 'Room size', 'How long echo hangs in the air. Mic check measures this for you.', 0.15, 1.5, 0.05, 's'),
      num('early', 'Keep first', 'Echo this early makes a voice sound full, so it stays.', 20, 60, 10, 'ms'),
    ] },
  { id: 'echo', group: 'Clean up', name: 'Speaker echo', icon: 'speaker-high', main: 'level', view: 'trace', trace: 'echo',
    about: 'Stops friends from hearing themselves through your speakers. Leave it off if you wear headphones.', words: 'aec acoustic echo cancellation speakers loopback feedback friends hear themselves',
    reading: (r) => cut(r.echo),
    params: [{ key: 'level', label: 'Strength', help: 'Strong removes more but can duck your voice while others talk.', options: [{ value: 'gentle', label: 'Gentle' }, { value: 'balanced', label: 'Balanced' }, { value: 'strong', label: 'Strong' }] }] },
  { id: 'focus', group: 'Clean up', name: 'Voice focus', icon: 'user-sound', main: 'amount', view: 'trace', trace: 'focus',
    about: 'Goes quiet between your words and turns down people talking further away.', words: 'gate expander background voices breathing silence threshold noise gate tv roommates',
    reading: (r) => cut(r.focus),
    params: [
      pct('amount', 'Amount', 'How far the gaps are turned down. 100% is full silence.'),
      num('reject', 'Ignore voices below', 'Voices this much quieter than yours count as background. Lower catches more people, but may catch you too.', 6, 50, 1, 'dB'),
      num('attack', 'Open', 'How fast sound comes back when you speak.', 1, 50, 1, 'ms'),
      num('hold', 'Hold', 'How long to wait after your last word.', 20, 1000, 10, 'ms'),
      num('release', 'Close', 'How gently sound fades out.', 20, 1500, 10, 'ms'),
    ] },
  { id: 'hum', group: 'Clean up', name: 'Electrical hum', icon: 'plug', main: 'amount', view: 'spectrum',
    about: 'Finds the steady buzz of power cables and cuts only those exact tones.', words: 'buzz mains 50 60 hz ground loop notch harmonics',
    reading: (r) => (r.hum > 0 ? `${r.hum} Hz found` : 'None found'),
    params: [
      pct('amount', 'Amount', 'Depth of the cuts.'),
      { key: 'mains', label: 'Frequency', help: 'Auto listens for it. North America uses 60 Hz, most other places 50 Hz.', options: [{ value: 'auto', label: 'Auto' }, { value: 'hz50', label: '50 Hz' }, { value: 'hz60', label: '60 Hz' }] },
      num('harmonics', 'Overtones', 'How many multiples of the hum to cut.', 1, 12, 1, ''),
    ] },
  { id: 'rumble', group: 'Clean up', name: 'Rumble', icon: 'truck', main: 'freq', view: 'spectrum',
    about: 'Cuts desk bumps, footsteps and traffic below your voice.', words: 'high pass low cut bass desk thump vibration wind hpf',
    reading: () => '',
    params: [num('freq', 'Cut below', 'Most voices start around 90 Hz, deep ones around 75 Hz.', 20, 250, 1, 'Hz', true), num('slope', 'Steepness', 'Steeper removes more just below the cut.', 12, 48, 12, 'dB/oct')] },
  { id: 'pops', group: 'Clean up', name: 'P and B pops', icon: 'wind', main: 'amount', view: 'trace', trace: 'pops',
    about: 'Catches the bursts of air that hit the mic on P and B.', words: 'plosive pop filter wind blow breath',
    reading: (r) => cut(r.pops),
    params: [pct('amount', 'Amount', 'Higher catches softer pops.'), num('freq', 'Up to', 'Pops live below this frequency.', 80, 250, 5, 'Hz')] },
  { id: 'clip', group: 'Clean up', name: 'Distorted peaks', icon: 'wave-square', main: 'sensitivity', view: 'trace', trace: 'clip',
    about: 'Rebuilds the tops of waves that got cut off because the mic was too loud.', words: 'declip clipping distortion overload crackle repair',
    reading: (r) => (r.clip > 0.3 ? 'Repairing' : ''),
    params: [pct('sensitivity', 'Sensitivity', 'Higher also repairs mics that distort well below full level.')] },

  { id: 'autoGain', group: 'Level', name: 'Auto gain', icon: 'arrows-vertical', main: 'target', view: 'trace', trace: 'autoGain',
    about: 'Turns you up when you lean back and down when you get loud, in real time.', words: 'agc automatic gain volume distance far away loud quiet shout scream normalize',
    reading: (r) => signed(r.autoGain + r.shout),
    params: [
      num('target', 'Target', 'The speaking level it aims for, before compression.', -36, -10, 1, 'dB'),
      num('maxBoost', 'Turn up at most', 'More reach for when you walk away from the mic.', 0, 40, 1, 'dB'),
      num('maxCut', 'Turn down at most', 'Room to tame a loud voice.', 0, 40, 1, 'dB'),
      num('upSpeed', 'Speed up', 'How fast it follows when you get quieter.', 1, 40, 1, 'dB/s'),
      num('downSpeed', 'Speed down', 'How fast it follows when you get louder.', 2, 80, 1, 'dB/s'),
      { key: 'shout', label: 'Catch shouting', help: 'Pulls sudden yells down within a millisecond.', toggle: true },
      num('shoutMargin', 'Shout starts at', 'How far above the target counts as shouting.', 6, 24, 1, 'dB'),
      { key: 'hardware', label: 'Lower the Windows mic level when it distorts', help: 'Software cannot undo a mic that overloads. This moves the slider in Windows, and puts it back when you quit.', toggle: true },
    ] },
  { id: 'loudness', group: 'Level', name: 'Even loudness', icon: 'equals', main: 'target', view: 'trace', trace: 'loudness',
    about: 'Keeps you at the same loudness from one call or recording to the next.', words: 'normalize lufs consistent volume level broadcast standard',
    reading: (r) => (r.lufs > -60 ? `${r.lufs.toFixed(0).replace('-', '\u2212')} LUFS` : ''),
    params: [
      num('target', 'Target', 'Voice chat sits near \u221220, podcasts at \u221216, YouTube at \u221214.', -32, -10, 1, 'LUFS'),
      num('range', 'Correct at most', 'Limits how far it may move your level.', 1, 20, 1, 'dB'),
      num('window', 'Listen for', 'Longer is steadier, shorter reacts sooner.', 2, 30, 1, 's'),
    ] },
  { id: 'boost', group: 'Level', name: 'Voice boost', icon: 'megaphone-simple', main: 'gain', view: 'trace', trace: 'limiter',
    about: 'Plain extra volume at the very end. The peak limiter keeps it from distorting.', words: 'amplify amplification louder volume gain quiet',
    reading: () => '', params: [num('gain', 'Boost', 'Added after everything else.', 0, 30, 0.5, 'dB')] },
  { id: 'compressor', group: 'Level', name: 'Compressor', icon: 'arrows-in-line-vertical', main: 'amount', view: 'trace', trace: 'compressor',
    about: 'Brings loud and soft syllables closer together, for that dense radio sound.', words: 'dynamics compress ratio threshold attack release knee makeup punch dense',
    reading: (r) => cut(r.compressor),
    params: [
      pct('amount', 'Amount', 'Mixes the compressed voice with the untouched one.'),
      num('threshold', 'Threshold', 'Sound above this gets turned down.', -50, 0, 1, 'dB'),
      num('ratio', 'Ratio', 'At 3, going 3 dB louder comes out 1 dB louder.', 1, 20, 0.5, ': 1'),
      num('attack', 'Attack', 'Slower lets the start of words punch through.', 0.5, 100, 0.5, 'ms', true),
      num('release', 'Release', 'How fast it lets go.', 20, 1000, 10, 'ms', true),
      num('knee', 'Softness', 'Eases into compression instead of switching on.', 0, 24, 1, 'dB'),
      num('makeup', 'Makeup', 'Volume added back afterwards.', 0, 18, 0.5, 'dB'),
    ] },
  { id: 'limiter', group: 'Level', name: 'Peak limiter', icon: 'arrow-line-up', main: 'ceiling', always: true, view: 'trace', trace: 'limiter',
    about: 'The last safety net. Nothing leaves Hush louder than this, so you never distort in a call.', words: 'ceiling clip peak true safety maximum',
    reading: (r) => cut(r.limiter),
    params: [num('ceiling', 'Ceiling', 'The loudest any peak may get.', -12, -0.1, 0.1, 'dB'), num('release', 'Release', 'How fast it recovers after a peak.', 10, 500, 10, 'ms')] },

  { id: 'autoTone', group: 'Tone', name: 'Studio tone', icon: 'magic-wand', main: 'amount', view: 'spectrum',
    about: 'Learns how this mic colors your voice, then bends it towards a studio mic.', words: 'eq match clarity presence muffled boxy thin nasal broadcast warm clear natural voicing auto equalizer enhance',
    reading: () => '',
    params: [
      pct('amount', 'Amount', 'How far to move towards the target sound.'),
      { key: 'voicing', label: 'Sound', help: 'Natural is neutral. Broadcast is fuller and brighter. Clear favors understanding. Warm is softer.', options: [{ value: 'natural', label: 'Natural' }, { value: 'broadcast', label: 'Broadcast' }, { value: 'clear', label: 'Clear' }, { value: 'warm', label: 'Warm' }] },
      num('maxChange', 'Change at most', 'Limits any single correction.', 1, 15, 1, 'dB'),
      num('speed', 'Learn over', 'Seconds of speech it averages.', 1, 30, 1, 's'),
    ] },
  { id: 'detail', group: 'Tone', name: 'Rebuild highs', icon: 'sun-dim', main: 'amount', view: 'spectrum',
    about: 'Creates the sparkle that cheap and Bluetooth mics never recorded.', words: 'exciter air treble muffled dull bluetooth headset bandwidth harmonic detail crisp',
    reading: () => '', params: [pct('amount', 'Amount', 'A little goes a long way.'), num('freq', 'Rebuild above', 'Set it to where your mic starts to fade.', 4000, 10000, 100, 'Hz', true)] },
  { id: 'deEss', group: 'Tone', name: 'Harsh S sounds', icon: 'scissors', main: 'amount', view: 'trace', trace: 'deEss',
    about: 'Softens piercing S and T sounds without dulling the rest.', words: 'de-esser deesser sibilance ess harsh sharp treble',
    reading: (r) => cut(r.deEss), params: [pct('amount', 'Amount', 'Too much makes you lisp.'), num('freq', 'Above', 'Higher voices need a higher setting.', 3500, 10000, 100, 'Hz', true)] },
  { id: 'eq', group: 'Tone', name: 'Equalizer', icon: 'sliders-horizontal', main: null, view: 'eq',
    about: 'Shape the tone by hand. Drag the points, or use the sliders.', words: 'eq bass treble mid presence air warmth low high shelf bell manual frequency',
    reading: () => '',
    params: [
      num('lowGain', 'Bass', 'Warmth and weight.', -15, 15, 0.5, 'dB'), num('lowFreq', 'Bass below', '', 40, 400, 1, 'Hz', true),
      num('mudGain', 'Low mids', 'Turn down if you sound boxy or muddy.', -15, 15, 0.5, 'dB'), num('mudFreq', 'Low mids at', '', 120, 900, 5, 'Hz', true), num('mudWidth', 'Low mids focus', 'Higher is narrower.', 0.3, 6, 0.1, ''),
      num('midGain', 'Mids', 'Turn down if you sound nasal.', -15, 15, 0.5, 'dB'), num('midFreq', 'Mids at', '', 300, 4000, 10, 'Hz', true), num('midWidth', 'Mids focus', 'Higher is narrower.', 0.3, 6, 0.1, ''),
      num('presenceGain', 'Presence', 'Turn up to cut through a game or music.', -15, 15, 0.5, 'dB'), num('presenceFreq', 'Presence at', '', 1500, 9000, 50, 'Hz', true), num('presenceWidth', 'Presence focus', 'Higher is narrower.', 0.3, 6, 0.1, ''),
      num('airGain', 'Air', 'Breath and openness.', -15, 15, 0.5, 'dB'), num('airFreq', 'Air above', '', 5000, 16000, 100, 'Hz', true),
    ] },
];
export const byId = Object.fromEntries(features.map((f) => [f.id, f]));

/** Finds features and single settings by name, description or everyday words. */
export function search(q: string, list = features) {
  const w = q.toLowerCase().trim().split(/\s+/).filter(Boolean);
  if (!w.length) return null;
  return list.map((f) => {
    const top = `${f.name} ${f.about} ${f.words}`.toLowerCase();
    const params = f.params.filter((p) => w.every((x) => `${f.name} ${p.label} ${p.help}`.toLowerCase().includes(x)) && w.some((x) => `${p.label} ${p.help}`.toLowerCase().includes(x)));
    return { f, params, hit: w.every((x) => top.includes(x)) || params.length > 0 };
  }).filter((r) => r.hit);
}
