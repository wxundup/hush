/** Outline in a box from -50 to 50: `n` soft bumps, each `deep` high. */
const bumps = (n: number, deep: number, turn = 0) => path((a) => (48 * (1 + deep * Math.cos(n * (a - turn)))) / (1 + deep));
const path = (r: (a: number) => number) => `M${Array.from({ length: 96 }, (_, i) => { const a = (i / 96) * 2 * Math.PI; return `${(r(a) * Math.cos(a)).toFixed(1)} ${(r(a) * Math.sin(a)).toFixed(1)}`; }).join('L')}Z`;
export const shapes = { circle: bumps(0, 0), clover: bumps(4, 0.19, Math.PI / 4), square: path((a) => 42 / (Math.abs(Math.cos(a)) ** 5 + Math.abs(Math.sin(a)) ** 5) ** 0.2), cookie: bumps(9, 0.065) };
export type Mark = [shape: keyof typeof shapes, tint: 'one' | 'two' | 'three' | 'four'];
/** Settings that belong together share a shape and a color, so a group is found without reading. */
export const marks: Record<string, Mark> = {
  'Clean up': ['circle', 'one'], Level: ['square', 'two'], Tone: ['cookie', 'three'], 'Change your voice': ['clover', 'four'],
  'Fix the picture': ['circle', 'one'], 'You and your room': ['clover', 'four'], Style: ['cookie', 'three'], Frame: ['square', 'two'],
};
const order = ['circle', 'clover', 'square', 'cookie'] as const, tints = ['three', 'two', 'four', 'one'] as const;
/** Sixteen different marks before one repeats, for things without a group, such as sounds. */
export const mark = (i: number): Mark => [order[i % 4], tints[(i + Math.floor(i / 4)) % 4]];
