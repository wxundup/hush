<script lang="ts">
  import Badge from './Badge.svelte'; import Choice from './Choice.svelte'; import Icon from './Icon.svelte'; import Pitch from './Pitch.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte'; import Spectrum from './Spectrum.svelte'; import Switch from './Switch.svelte'; import Trace from './Trace.svelte'; import VoicePad from './VoicePad.svelte';
  import { redrawing, smoothing } from './look'; import type { Feature } from './schema'; import { marks } from './shapes'; import { MIC_ONLY, hush } from './state.svelte'; import { dial } from './voices';
  let { f }: { f: Feature } = $props();
  const s = $derived(hush.sound[f.id]), d = $derived(hush.base[f.id]), off = $derived(!f.always && !s.on), pad = $derived(f.id === 'voice' && hush.page !== 'files');
  const changed = $derived(f.params.some((p) => { const a = s[p.key], b = d[p.key]; return typeof a === 'number' ? Math.abs(a - b) > 1e-3 * Math.max(1, Math.abs(b)) : a !== b; }));
  /** While the voice changer is off, your voice is at 0, whatever it was set to before. */
  const val = (k: string) => (pad && off && (k === 'pitch' || k === 'size') ? 0 : s[k]), put = (k: string, v: unknown) => (pad && (k === 'pitch' || k === 'size') ? dial({ [k]: v as number }) : hush.edit(f.id, k, v));
  let list = $state<HTMLElement>();
  $effect(() => { if (hush.spot) list?.querySelector(`[data-key="${hush.spot}"]`)?.scrollIntoView({ block: 'center' }); });
</script>
<div class="body">
  <header><Badge dark mark={marks[f.group]} icon={f.icon} size={54} /><div><h2>{f.name}</h2>{#if f.about}<p>{f.about}</p>{/if}</div>
    {#if changed}<button class="btn plain" type="button" title="Back to the factory settings" onclick={() => hush.resetFeature(f.id)}><Icon name="arrow-counter-clockwise" size={18} />Reset</button>{/if}</header>
  {#if f.id === 'smooth' && s.on}<p role="status">{smoothing(hush.cam)}</p>{/if}
  {#if f.id === 'face' && s.on}<p role="status">{redrawing(hush.cam)}</p>{/if}
  <div class={['cols', { one: f.view === 'none', eq: f.view === 'eq' }]}>
    {#if f.view !== 'none'}<div class="view">{#if pad}<VoicePad />{/if}{#if f.view === 'trace'}<Trace name={f.trace!} />{:else if f.view === 'pitch'}<Pitch />{:else}<Spectrum id={f.id} />{/if}
      {#if f.picks && !pad}<div class="picks">{#each f.picks as p (p.label)}<button class={['btn', { lit: !off && Object.entries(p.set).every(([k, v]) => Math.abs(s[k] - v) < 0.01) }]} type="button" onclick={() => hush.pick(f.id, p.set)}>{p.label}</button>{/each}</div>{/if}</div>{/if}
    <div class="params" bind:this={list}>
      {#each f.params.filter((p) => hush.page !== 'files' || !MIC_ONLY.includes(p.key)) as p (p.key)}
        <div class={['param', { off, spot: hush.spot === p.key }]} data-key={p.key}>
          {#if 'toggle' in p}<div class="line"><h3>{p.label}</h3><Switch on={s[p.key]} label={p.label} change={(v) => hush.edit(f.id, p.key, v)} /></div>
          {:else if 'options' in p}<h3>{p.label}</h3>{#if p.options.length > 4}<Select label={p.label} value={s[p.key]} options={p.options} change={(v) => hush.edit(f.id, p.key, v)} />{:else}<Choice value={s[p.key]} options={p.options} label={p.label} change={(v) => hush.edit(f.id, p.key, v)} />{/if}
          {:else}<h3>{p.label}</h3><Slider {p} value={val(p.key)} reset={d[p.key]} change={(v) => put(p.key, v)} name="{f.name}, {p.label}" />{/if}
          {#if p.help}<p>{p.help}</p>{/if}
        </div>
      {/each}
    </div>
  </div>
</div>
<style>
  .body { padding: 6px 4px 24px; container-type: inline-size; } header { display: flex; align-items: center; gap: 14px; margin-bottom: 16px; } header > div { flex: 1; min-width: 0; } header .btn { flex: none; margin-right: -4px; } p { color: var(--soft); text-wrap: pretty; } header p { max-width: 64ch; margin-top: 2px; } header + p { margin-bottom: 14px; }
  .cols { display: grid; gap: 22px 28px; } .view { min-width: 0; } .view > :global(* + figure) { margin-top: 14px; }
  .picks { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; margin-top: 14px; } .picks .btn { padding: 0 6px; }
  .params { display: grid; align-content: start; gap: 16px 28px; } .param p { font-size: 13.5px; } .param :global(.select), .param :global(.choice) { display: flex; margin: 6px 0; } .param :global(select) { width: 100%; }
  .line { display: flex; align-items: center; justify-content: space-between; gap: 12px; } .off h3 { color: var(--soft); } .spot { animation: here 1.6s ease-out; } @keyframes here { 0%, 40% { background: var(--hover); box-shadow: 0 0 0 8px var(--hover); border-radius: 4px; } }
  @container (min-width: 510px) { .cols:not(.one, .eq) { grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr); } .one .params, .eq .params { grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); } }
</style>
