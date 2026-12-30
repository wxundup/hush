<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Choice from './Choice.svelte'; import Icon from './Icon.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { dials, kinds } from './look'; import { hush } from './state.svelte'; import type { Mode } from './types';
  const c = $derived(hush.cam), s = $derived(c.status), r = $derived(c.rig), k = $derived(c.cameras.known), sheet = $derived(c.cameras.sheet), chosen = $derived(c.cameras.chosen);
  const id = (m: Mode) => `${m.kind} ${m.w} ${m.h} ${Math.round(m.fps)}`, size = (m: { w: number; h: number }) => `${m.w} \u00d7 ${m.h}`;
  const sizes = $derived(sheet?.sizes ?? []), biggest = $derived(sizes.length ? sizes.reduce((a, b) => (b.w * b.h > a.w * a.h ? b : a)) : null);
  const facts = $derived(([
    ['Sensor', k?.sensor], ['Resolution', k?.megapixels && `${+k.megapixels.toFixed(1)} megapixels`], ['Lens', [k?.aperture && `f/${+k.aperture.toFixed(1)}`, k?.fov && `${k.fov}\u00b0 wide`].filter(Boolean).join(', ')], ['Focus', k?.focus && { auto: 'Automatic', fixed: 'Fixed', manual: 'By hand' }[k.focus]],
    ['Largest picture', biggest && size(biggest)], ['Fastest', sizes.length && `${Math.round(Math.max(...sizes.flatMap((x) => x.fps)))} fps`], ['Connection', sheet && `USB ${sheet.usb}`], ['Firmware', sheet?.firmware], ['Maker', !k && sheet?.maker],
  ] as [string, string | false | null | undefined | 0][]).filter((f) => f[1]));
  /** Windows lists its own unpacked copy of a JPEG size as uncompressed. */
  const sent = (m: Mode) => (m.kind === 'nv12' && !sizes.some((x) => x.kind === 'NV12' && x.w === m.w && x.h === m.h) ? 'JPEG' : kinds[m.kind]);
  /** Some webcams list two hundred sizes. These are the ones worth picking: big enough, and either smooth or the fastest that size has. */
  const useful = $derived(s.modes.filter((m) => (r.mode && id(m) === id(r.mode)) || (m.h >= 360 && m.fps >= 9.5 && !s.modes.some((x) => x !== m && m.kind !== 'yuy2' && x.kind === 'yuy2' && x.w === m.w && x.h === m.h && Math.round(x.fps) === Math.round(m.fps)) && (m.fps > 23 || !s.modes.some((x) => x.w === m.w && x.h === m.h && x.fps > m.fps + 1)))));
  const slowed = $derived(r.trials.filter((t) => t.slow && t.fps > t.slow * 1.2)), best = $derived(slowed.length ? slowed.find((t) => s.mode && id(t.mode) === id(s.mode)) ?? slowed.reduce((a, b) => (b.fps / b.slow! > a.fps / a.slow! ? b : a)) : null);
  const modes = $derived([{ value: '', label: s.mode && !r.mode ? `Automatic, ${size(s.mode)} at ${Math.round(s.mode.fps)}` : 'Automatic' }, ...useful.toSorted((a, b) => b.w * b.h - a.w * a.h || b.fps - a.fps).map((m) => ({ value: id(m), label: `${size(m)} at ${Math.round(m.fps)}, ${sent(m)}` }))]);
</script>
<header><h2>{k?.name ?? sheet?.product ?? chosen?.name ?? 'No camera yet'}</h2></header>
{#if !chosen}<p class="about">Plug in a webcam and Hush reads what it can do from the camera itself.</p>
{:else}
{#if facts.length}<dl>{#each facts as [a, b] (a)}<div><dt>{a}</dt><dd>{b}</dd></div>{/each}</dl>{/if}
{#if k?.note}<p class="about">{k.note}</p>{/if}
{#if sheet?.faster}<p class="tip"><Icon name="warning" size={18} />This camera can use USB 3, but it sits in a slower port. Move it to a USB 3 port for larger and faster pictures.</p>{/if}

<div class="block"><div class="line"><div><h3>Find its real limits</h3><p>{r.trials.length ? (best ? `In this light the camera drops to ${Math.round(best.slow!)} fps by itself. Hush holds it at ${Math.round(best.fps)}.` : 'Automatic now goes by these results.') : 'Runs every size and format for a moment and measures what really arrives. Takes about 15 seconds.'}</p></div>
  <button class={['btn', { main: !r.trials.length }]} type="button" disabled={s.phase === 'testing' || s.covered} onclick={() => invoke('camera_test', { on: true })}>{r.trials.length ? 'Test again' : 'Test my camera'}</button></div>
  {#if r.trials.length}<table><thead><tr><th>Picture</th><th>Sent as</th><th>By itself</th><th>With Hush</th></tr></thead><tbody>{#each r.trials as t (id(t.mode))}<tr class={{ used: s.mode && id(s.mode) === id(t.mode) }}><td>{size(t.mode)}</td><td>{sent(t.mode)}</td><td>{t.slow ? `${Math.round(t.slow)} fps` : ''}</td><td>{t.error ? 'Does not work' : `${Math.round(t.fps)} fps`}</td></tr>{/each}</tbody></table>{/if}
</div>

<div class="params">
  <div><h3>Prefer</h3><Choice label="Prefer" value={r.priority} options={[{ value: 'picture', label: 'Best picture' }, { value: 'speed', label: 'Highest frame rate' }]} change={(v) => hush.setCamera({ rig: { priority: v as any, mode: null } })} /></div>
  <div><h3>Picture size</h3><Select label="Picture size" value={r.mode ? id(r.mode) : ''} options={modes} change={(v) => hush.setCamera({ rig: { mode: s.modes.find((m) => id(m) === v) ?? null } })} /></div>
  {#if s.maySlow !== null}<div class="line"><div><h3>Full speed in dim light</h3><p>Webcams slow down to collect more light. Hush keeps the speed and brightens the picture itself.</p></div><Switch label="Full speed in dim light" on={r.fullSpeed} change={(v) => hush.setCamera({ rig: { fullSpeed: v } })} /></div>{/if}
  {#if s.dials.some((d) => d.id === 'sharpness')}<div class="line"><div><h3>Skip its own sharpening</h3><p>It draws pale outlines around everything. Hush sharpens afterwards, without them.</p></div><Switch label="Skip its own sharpening" on={r.soft} change={(v) => hush.setCamera({ rig: { soft: v } })} /></div>{/if}
  {#if s.mains !== null}<div><h3>Flickering lamps</h3><Choice label="Flickering lamps" value={String(r.mains ?? s.mains)} options={[{ value: '0', label: 'Ignore' }, { value: '1', label: '50 Hz' }, { value: '2', label: '60 Hz' }]} change={(v) => hush.setCamera({ rig: { mains: +v } })} /><p>North America uses 60 Hz, most other places 50 Hz.</p></div>{/if}
</div>

{#if s.dials.length}
<div class="line dialhead"><h3>Controls inside the camera</h3>{#if Object.keys(r.dials).length}<button class="btn plain" type="button" onclick={() => hush.setCamera({ rig: { dials: {} } })}>Reset all</button>{/if}</div>
<div class="params">
  {#each s.dials.filter((d) => d.canManual || d.canAuto) as d (d.id)}{const x = $derived(dials[d.id])}
    <div class="dial"><h3>{x.name}</h3>{#if d.canAuto}<label class="auto"><span>Auto</span><Switch label="{x.name}, automatic" on={d.auto} change={(v) => hush.setDial(d.id, d.value, v)} /></label>{/if}
      <Slider p={{ key: d.id, label: x.name, help: '', min: d.min, max: d.max, step: d.step, unit: '' }} value={d.value} off={d.auto} reset={d.def} show={x.show} change={(v) => hush.setDial(d.id, v, false)} /></div>
  {/each}
</div>
<p class="about last">Your camera gets its own settings back when Hush lets go of it.</p>
{/if}
{/if}
<style>
  header { display: flex; align-items: center; min-height: 36px; } p { color: var(--soft); font-size: 13px; text-wrap: pretty; } .about { margin: 8px 0 0; } .last { margin-top: 20px; }
  dl { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px 20px; margin: 8px 0 0; } dt { color: var(--soft); font-size: 13px; } dd { margin: 0; font-weight: 600; }
  .tip { display: flex; gap: 10px; margin-top: 14px; padding: 10px 12px; border-radius: 8px; background: var(--voice-soft); color: var(--ink); }
  .block { margin-top: 20px; } .line { display: flex; align-items: center; justify-content: space-between; gap: 20px; } .line > .btn { flex: none; }
  table { width: 100%; margin-top: 10px; border-collapse: collapse; } th { color: var(--soft); font-size: 13px; font-weight: 500; text-align: left; } th, td { padding: 6px 8px 6px 0; border-bottom: 1px solid var(--line); } th:nth-child(n + 3), td:nth-child(n + 3) { width: 88px; padding-right: 0; text-align: right; } .used td { color: var(--voice); font-weight: 600; }
  .params { display: grid; grid-template-columns: repeat(auto-fit, minmax(270px, 1fr)); gap: 18px 32px; margin-top: 22px; } .params :global(.choice), .params :global(.select) { display: flex; margin: 6px 0; } .params :global(select) { width: 100%; }
   .params > .line { align-items: flex-start; }
  .dialhead { min-height: 36px; margin-top: 28px; } .dialhead + .params { margin-top: 8px; } .dial { display: grid; grid-template-columns: 1fr auto; align-items: center; min-height: 52px; } .dial > :global(.slider) { grid-column: 1 / -1; } .auto { display: flex; align-items: center; gap: 8px; color: var(--soft); font-size: 13px; }
</style>
