import { hush } from './state.svelte';
/** Choices for the microphone menu. Hush's own mic is left out, or it would listen to itself. */
export function inputs() {
  const l = hush.live.devices.inputs.filter((d) => d.kind !== 'hush'), real = l.filter((d) => d.kind === 'real'), auto = real.find((d) => d.default) ?? real[0] ?? l[0], c = hush.chosen.input;
  const o = [{ value: '', label: auto ? `Automatic, ${auto.name}` : 'No microphone found' }, ...l.map((d) => ({ value: d.id, label: d.name }))];
  if (c && !l.some((d) => d.id === c)) o.push({ value: c, label: 'Unplugged mic' });
  return o;
}
export function outputs() {
  const all = hush.live.devices.outputs, c = hush.chosen.output, st = hush.live.status;
  const o = [
    { value: '', label: st.outputName && !c ? `Automatic, ${st.outputName}` : c ? 'Automatic' : 'Nowhere yet' },
    { value: 'hush', label: hush.live.driver === 'missing' ? 'Hush, needs setup' : 'Hush microphone' },
    ...all.filter((d) => d.kind === 'virtual').map((d) => ({ value: d.id, label: d.name })),
    ...all.filter((d) => d.kind === 'real').map((d) => ({ value: d.id, label: `${d.name}, out loud` })),
  ];
  if (c && !o.some((d) => d.value === c)) o.push({ value: c, label: 'Unplugged device' });
  return o;
}
export function pickOutput(v: string) {
  if (v === 'hush' && hush.live.driver === 'missing') { hush.setup = true; return; }
  hush.setDevices({ output: v });
}
