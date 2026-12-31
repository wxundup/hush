import type { Feature, Param } from './schema'; import type { Cam, Reading, Tool } from './types';
const pct = (key: string, label: string, help: string, min = 0): Param => ({ key, label, help, min, max: 1, step: 0.01, unit: '%', percent: true });
const say = (f: (r: Reading) => string) => f as unknown as Feature['reading']; const none = say(() => '');

export const lookGroups = ['Fix the picture', 'You and your room', 'Style', 'Frame'];
export const lookFeatures: Feature[] = [
  { id: 'clean', group: 'Fix the picture', name: 'Grain and blotches', icon: 'broom', main: 'amount', view: 'none',
    about: 'Compares each picture with the ones before it and keeps what is really there. This is what makes a cheap sensor look like a big one.', words: 'noise denoise grain dark low light iso compression blocks artifacts smooth clean blotch',
    reading: say((r) => (r.noise > 0.03 ? 'Very grainy' : r.noise > 0.014 ? 'Grainy' : r.noise > 0.005 ? 'Some grain' : 'Clean')),
    params: [
      pct('amount', 'Amount', 'Higher is smoother. Lower it if skin or fabric starts to look flat.'),
      pct('trail', 'Look back', 'How many earlier pictures help. Lower it if fast hands leave a trail.'),
      pct('blocks', 'Compression squares', 'Evens out the small squares that webcams make when they compress.'),
    ] },
  { id: 'detail', group: 'Fix the picture', name: 'Sharpness', icon: 'eyeglasses', main: 'amount', view: 'none',
    about: 'Brings back eyes, hair and fabric without drawing halos around them.', words: 'sharp sharpen detail blurry soft focus crisp clarity upscale resolution',
    reading: none, params: [pct('amount', 'Amount', 'Too much makes low resolution cameras look harsh.'), pct('fine', 'Fine detail', 'Higher favors hair and fabric, lower favors the shape of the face.')] },
  { id: 'light', group: 'Fix the picture', name: 'Light', icon: 'sun', main: 'amount', view: 'none',
    about: 'Sets the brightness by looking at you first and the room second.', words: 'exposure brightness dark bright backlight window face shadow auto gain light',
    reading: say((r) => (Math.abs(r.gain) < 0.05 ? '' : `${r.gain > 0 ? 'Brighter' : 'Darker'} ${Math.round(Math.abs(Math.exp(r.gain) - 1) * 100)}%`)),
    params: [pct('amount', 'Automatic', 'At 0% the brightness stays as the camera sends it.'), pct('brightness', 'Brightness', 'Your own correction on top.', -1), pct('face', 'Light on your face', 'Lifts you out of the shadow when the light is behind you.')] },
  { id: 'white', group: 'Fix the picture', name: 'Natural colors', icon: 'thermometer', main: 'amount', view: 'none',
    about: 'Takes the orange, green or blue tint out of the whole picture. Colored lights on a wall stay colored.', words: 'white balance temperature warm cold tint yellow orange blue green color cast skin',
    reading: say((r) => (Math.abs(r.warmth) < 0.04 ? '' : r.warmth < 0 ? 'Was too warm' : 'Was too cold')),
    params: [pct('amount', 'Automatic', 'At 0% the colors stay as the camera sends them.'), pct('warmth', 'Warmth', 'Left is cooler, right is warmer.', -1), pct('tint', 'Tint', 'Left is greener, right is pinker.', -1)] },
  { id: 'smooth', group: 'Fix the picture', name: '60 pictures a second', icon: 'film-strip', main: null, view: 'none',
    about: 'Builds the missing picture between every two from a 30 fps camera, by following how everything moved. Adds about 17 ms of delay.', words: 'fps frame rate smooth motion interpolation 60 refresh fluid overclock',
    reading: none, params: [] },
  { id: 'face', group: 'Fix the picture', name: '4K face detail', icon: 'arrows-out', main: null, view: 'none',
    about: 'When another app takes Hush Camera in 4K, a stronger AI model draws your face again at twice the size. The rest of the picture is enlarged the normal way.', words: '4k uhd 2160 upscale upscaler enlarge resolution super ai face eyes hair detail',
    reading: none, params: [] },

  { id: 'blur', group: 'You and your room', name: 'Background blur', icon: 'aperture', main: 'amount', view: 'none',
    about: 'Works out how far away everything is, then blurs it the way a wide open lens does.', words: 'bokeh depth of field portrait background blur lens dslr aperture f1.4 shallow',
    reading: say((r) => (r.person ? '' : 'Nobody seen')),
    params: [pct('amount', 'Amount', 'Around 45% looks like a fast portrait lens.'), pct('depth', 'Follow distance', 'At 100% things close to you stay sharper than the far wall. At 0% everything behind you is equally soft.'), pct('glow', 'Glowing lights', 'Turns lamps and screens into bright discs.'), pct('edge', 'Cut at the edge', 'Raise it if a rim of the room stays sharp around your hair. Lower it if hair disappears.')] },
  { id: 'room', group: 'You and your room', name: 'Dim the room', icon: 'lamp', main: 'dim', view: 'none',
    about: 'Turns the room down behind you, so your face is the brightest thing in the picture.', words: 'background darken dim room saturation gray subject separation spotlight',
    reading: none, params: [pct('dim', 'Amount', 'Like switching off a lamp behind you.'), pct('color', 'Take color out', 'At 100% the room is black and white and you are not.')] },
  { id: 'skin', group: 'You and your room', name: 'Skin', icon: 'smiley', main: 'amount', view: 'none',
    about: 'Evens out red patches and shine. Pores and freckles stay.', words: 'skin smooth beauty makeup face blemish retouch soften',
    reading: none, params: [pct('amount', 'Amount', 'Above 60% it starts to look like makeup.')] },

  { id: 'color', group: 'Style', name: 'Color style', icon: 'palette', main: 'look', view: 'none',
    about: 'The overall mood, like the picture profile of a real camera.', words: 'grade lut color grading cinematic teal orange film warm cool black white mono contrast saturation vibrance',
    reading: none, params: [
      { key: 'look', label: 'Style', help: '', options: [{ value: 'clean', label: 'Clean' }, { value: 'warm', label: 'Warm' }, { value: 'cinema', label: 'Cinema' }, { value: 'film', label: 'Film' }, { value: 'cool', label: 'Cool' }, { value: 'mono', label: 'Black and white' }] },
      pct('amount', 'Strength', 'How much of the style to use.'), pct('contrast', 'Contrast', 'Deeper shadows and brighter highlights.', -1), pct('saturation', 'Color', 'Left is grayer, right is richer.', -1) ] },
  { id: 'lens', group: 'Style', name: 'Lens feel', icon: 'camera', main: 'bloom', view: 'none',
    about: 'The small flaws of a real lens that webcams do not have.', words: 'bloom glow vignette grain film lens cinematic halation edges dark corners',
    reading: none, params: [pct('bloom', 'Glow', 'Bright spots spread a little light around them.'), pct('vignette', 'Darker corners', 'Pulls the eye towards you.'), pct('grain', 'Film grain', 'Fine, even grain in place of the camera\u2019s own.')] },

  { id: 'framing', group: 'Frame', name: 'Follow me', icon: 'user-focus', main: 'zoom', view: 'none',
    about: 'Zooms in and keeps you in the middle when you move, like someone behind the camera.', words: 'auto framing center stage zoom crop pan follow track face position',
    reading: say((r) => (r.person ? '' : 'Nobody seen')), params: [
      { key: 'zoom', label: 'Zoom', help: 'A higher camera resolution leaves more room to zoom.', min: 1, max: 3, step: 0.05, unit: '\u00d7' },
      { key: 'follow', label: 'Follow my face', help: 'Off keeps the zoomed picture where you put it.', toggle: true },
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
