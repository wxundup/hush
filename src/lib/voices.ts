import { byId } from './schema'; import { hush } from './state.svelte';
/** The ready-made voices, with your own first. */
export const voices = [{ id: 'mine', label: 'My voice', pitch: 0, size: 0, set: null as Record<string, number> | null }, ...byId.voice.picks!.map((p) => ({ id: p.label, label: p.label, pitch: p.set.pitch, size: p.set.size, set: p.set as Record<string, number> | null }))];
export const effects = [{ id: 'phone', label: 'Phone' }, { id: 'radio', label: 'Radio' }, { id: 'hall', label: 'Hall' }, { id: 'robot', label: 'Robot' }] as const;
export const isOn = (v: (typeof voices)[number]) => (v.set ? hush.mic.voice.on && Object.entries(v.set).every(([k, x]) => Math.abs(hush.mic.voice[k] - x) < 0.01) : !hush.mic.voice.on);
export const voiceName = () => voices.find(isOn)?.label ?? 'Your own';
/** These always change the live mic, whatever page is open. */
export function wear(v: (typeof voices)[number]) { hush.changeMic((m) => { if (v.set) Object.assign(m.voice, v.set, { on: true }); else m.voice.on = false; }); }
export function wearEffect(kind: string) { hush.changeMic((m) => { if (m.effect.on && m.effect.kind === kind) m.effect.on = false; else Object.assign(m.effect, { on: true, kind }); }); }
/** Moves the voice by hand. While the voice changer is off it stands at 0, so it also has to start from there. */
export function dial(set: Record<string, number>) {
  const v = hush.mic.voice; if (!v.on) { if (!Object.values(set).some(Boolean)) return; hush.changeMic((m) => Object.assign(m.voice, { pitch: 0, size: 0, on: true })); }
  for (const [k, x] of Object.entries(set)) if (hush.mic.voice[k] !== x) hush.edit('voice', k, x);
}
export const sing = () => hush.changeMic((m) => { m.inTune.on = !m.inTune.on; });
