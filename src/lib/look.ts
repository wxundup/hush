import type { Feature, Param } from './schema'; import type { Cam, Reading, Tool } from './types';
const pct = (key: string, label: string, help: string, min = 0): Param => ({ key, label, help, min, max: 1, step: 0.01, unit: '%', percent: true });
const say = (f: (r: Reading) => string) => f as unknown as Feature['reading']; const none = say(() => '');

export const lookGroups = ['Fix the picture', 'You and your room', 'Style', 'Frame'];
export const lookFeatures: Feature[] = [
  { id: 'clean', group: 'Fix the picture', name: 'Grain and blotches', icon: 'broom', main: 'amount', view: 'none',
    about: '', words: 'noise denoise grain dark low light iso compression blocks artifacts smooth clean blotch',
    reading: say((r) => (r.noise > 0.03 ? 'Very grainy' : r.noise > 0.014 ? 'Grainy' : r.noise > 0.005 ? 'Some grain' : 'Clean')),
    params: [
      pct('amount', 'Amount', ''),
      pct('trail', 'Look back', 'How many earlier pictures help. Lower it if fast hands leave a trail.'),
      pct('blocks', 'Compression squares', ''),
    ] },
  { id: 'detail', group: 'Fix the picture', name: 'Sharpness', icon: 'eyeglasses', main: 'amount', view: 'none',
    about: '', words: 'sharp sharpen detail blurry soft focus crisp clarity upscale resolution',
    reading: none, params: [pct('amount', 'Amount', ''), pct('fine', 'Fine detail', 'Higher favors hair and fabric, lower favors the shape of the face.')] },
  { id: 'light', group: 'Fix the picture', name: 'Light', icon: 'sun', main: 'amount', view: 'none',
    about: '', words: 'exposure brightness dark bright backlight window face shadow auto gain light',
    reading: say((r) => (Math.abs(r.gain) < 0.05 ? '' : `${r.gain > 0 ? 'Brighter' : 'Darker'} ${Math.round(Math.abs(Math.exp(r.gain) - 1) * 100)}%`)),
    params: [pct('amount', 'Automatic', ''), pct('brightness', 'Brightness', '', -1), pct('face', 'Light on your face', '')] },
  { id: 'white', group: 'Fix the picture', name: 'Natural colors', icon: 'thermometer', main: 'amount', view: 'none',
    about: '', words: 'white balance temperature warm cold tint yellow orange blue green color cast skin',
    reading: say((r) => (Math.abs(r.warmth) < 0.04 ? '' : r.warmth < 0 ? 'Was too warm' : 'Was too cold')),
    params: [pct('amount', 'Automatic', ''), pct('warmth', 'Warmth', '', -1), pct('tint', 'Tint', 'Left is greener, right is pinker.', -1)] },
  { id: 'smooth', group: 'Fix the picture', name: '60 pictures a second', icon: 'film-strip', main: null, view: 'none',
    about: 'Builds the missing pictures for a 30 fps camera. Adds about 17 ms of delay.', words: 'fps frame rate smooth motion interpolation 60 refresh fluid overclock',
    reading: none, params: [] },
  { id: 'face', group: 'Fix the picture', name: '4K face detail', icon: 'arrows-out', main: null, view: 'none',
    about: 'When another app takes Hush Camera in 4K, an AI model draws your face at twice the size.', words: '4k uhd 2160 upscale upscaler enlarge resolution super ai face eyes hair detail',
    reading: none, params: [] },

  { id: 'blur', group: 'You and your room', name: 'Background blur', icon: 'aperture', main: 'amount', view: 'none',
    about: '', words: 'bokeh depth of field portrait background blur lens dslr aperture f1.4 shallow',
    reading: say((r) => (r.person ? '' : 'Nobody seen')),
    params: [pct('amount', 'Amount', ''), pct('depth', 'Follow distance', 'At 100% things close to you stay sharper than the far wall. At 0% everything behind you is equally soft.'), pct('glow', 'Glowing lights', ''), pct('edge', 'Cut at the edge', 'Raise it if a rim of the room stays sharp around your hair. Lower it if hair disappears.')] },
  { id: 'room', group: 'You and your room', name: 'Dim the room', icon: 'lamp', main: 'dim', view: 'none',
    about: '', words: 'background darken dim room saturation gray subject separation spotlight',
    reading: none, params: [pct('dim', 'Amount', ''), pct('color', 'Take color out', '')] },
  { id: 'skin', group: 'You and your room', name: 'Skin', icon: 'smiley', main: 'amount', view: 'none',
    about: '', words: 'skin smooth beauty makeup face blemish retouch soften',
    reading: none, params: [pct('amount', 'Amount', '')] },

  { id: 'color', group: 'Style', name: 'Color style', icon: 'palette', main: 'look', view: 'none',
    about: '', words: 'grade lut color grading cinematic teal orange film warm cool black white mono contrast saturation vibrance',
    reading: none, params: [
      { key: 'look', label: 'Style', help: '', options: [{ value: 'clean', label: 'Clean' }, { value: 'warm', label: 'Warm' }, { value: 'cinema', label: 'Cinema' }, { value: 'film', label: 'Film' }, { value: 'cool', label: 'Cool' }, { value: 'mono', label: 'Black and white' }] },
      pct('amount', 'Strength', ''), pct('contrast', 'Contrast', '', -1), pct('saturation', 'Color', '', -1) ] },
  { id: 'lens', group: 'Style', name: 'Lens feel', icon: 'camera', main: 'bloom', view: 'none',
    about: '', words: 'bloom glow vignette grain film lens cinematic halation edges dark corners',
    reading: none, params: [pct('bloom', 'Glow', ''), pct('vignette', 'Darker corners', ''), pct('grain', 'Film grain', '')] },

  { id: 'framing', group: 'Frame', name: 'Follow me', icon: 'user-focus', main: 'zoom', view: 'none',
    about: '', words: 'auto framing center stage zoom crop pan follow track face position',
    reading: say((r) => (r.person ? '' : 'Nobody seen')), params: [
      { key: 'zoom', label: 'Zoom', help: '', min: 1, max: 3, step: 0.05, unit: '\u00d7' },
      { key: 'follow', label: 'Follow my face', help: '', toggle: true },
      pct('speed', 'Calmness', 'Higher waits longer and glides slower.'), pct('x', 'Left or right', '', -1), pct('y', 'Up or down', '', -1) ] },
];
export const lookById = Object.fromEntries(lookFeatures.map((f) => [f.id, f]));

/** Whether the extra pictures reach anyone. The other app decides how many it takes, so switching this on can change nothing there. */
export function smoothing(c: Cam) {
  const s = c.status; if (s.phase !== 'live') return ''; const by = c.tools.find((t) => t.changes);
  if (by) return `Off for now, because ${by.name} changes your picture.`;
  if (s.fps > 41) return 'Your camera already sends this many by itself.';
  if (!s.asked) return 'You see it here now. Other apps get it when they ask for 60 fps. In OBS, open the properties of Hush Camera, set Resolution/FPS Type to Custom and FPS to 60.';
  return s.asked[2] > 50 ? `The app that uses Hush Camera asked for 60 and gets ${Math.round(s.sent)} a second.` : `The app that uses Hush Camera asked for ${Math.round(s.asked[2])} a second, so it gets no extra pictures. Look for a frame rate setting in that app.`;
}

/** Whether the face is being drawn again right now, and if not, what it takes. */
export function redrawing(c: Cam) {
  if (!c.improve) return '';
  const s = c.status; if (s.phase !== 'live') return '';
  if (!s.asked) return 'Starts when another app asks for 4K. In OBS, open the properties of Hush Camera, set Resolution/FPS Type to Custom, Resolution to 3840x2160 and FPS to 30.';
  if (s.asked[1] <= 1440) return `The app that uses Hush Camera asked for ${s.asked[0]}x${s.asked[1]}, so this is not needed. It starts at 3840x2160.`;
  return { loading: 'Getting ready.', on: 'Working on your face now.', nobody: 'No face in the picture.', busy: 'Paused, because your graphics card has no time left for it. It comes back by itself.', failed: 'Your graphics card cannot run this. The whole picture is enlarged the normal way.', off: 'Not needed. Your webcam already sends this much detail.' }[s.face];
}

/** What a connected script or program is doing, in words. */
export const doing = (t: Tool) => { const v = [t.changes ? 'changes your picture' : t.sees && 'sees your picture', t.draws && 'draws on it'].filter(Boolean); return v.length ? `${t.name} ${v.join(' and ').replace(/^draws on it$/, 'draws on your picture')}` : `${t.name} is connected`; };
export const kinds: Record<string, string> = { mjpg: 'JPEG', nv12: 'Uncompressed', yuy2: 'Uncompressed', i420: 'Uncompressed' };
export const dials: Record<string, { name: string; show?: (v: number) => string }> = {
  exposure: { name: 'Shutter', show: (v) => (v < 0 ? `1/${2 ** -v} s` : `${2 ** v} s`) }, gain: { name: 'Sensor gain' }, focus: { name: 'Focus' }, zoom: { name: 'Zoom' }, pan: { name: 'Pan' }, tilt: { name: 'Tilt' }, roll: { name: 'Roll' }, iris: { name: 'Iris' },
  white: { name: 'White balance', show: (v) => `${v} K` }, brightness: { name: 'Brightness' }, contrast: { name: 'Contrast' }, saturation: { name: 'Saturation' }, sharpness: { name: 'Sharpening' }, gamma: { name: 'Gamma' }, hue: { name: 'Hue' }, backlight: { name: 'Backlight compensation' },
};
