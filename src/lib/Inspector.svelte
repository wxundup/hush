<script lang="ts">
  import Choice from './Choice.svelte'; import Icon from './Icon.svelte'; import Slider from './Slider.svelte'; import Pitch from './Pitch.svelte'; import Select from './Select.svelte'; import Spectrum from './Spectrum.svelte'; import Switch from './Switch.svelte'; import Trace from './Trace.svelte';
  import { redrawing, smoothing } from './look'; import { MIC_ONLY, hush } from './state.svelte';
  const f = $derived(hush.feature!); const s = $derived(hush.sound[f.id]); const d = $derived(hush.base[f.id]);
  const off = $derived(!f.always && !s.on);
  const changed = $derived(f.params.some((p) => { const a = s[p.key], b = d[p.key]; return typeof a === 'number' ? Math.abs(a - b) > 1e-3 * Math.max(1, Math.abs(b)) : a !== b; }));
  let list = $state<HTMLElement>();
  $effect(() => { if (hush.spot) list?.querySelector(`[data-key="${hush.spot}"]`)?.scrollIntoView({ block: 'center' }); });
</script>
<header>
  <h2>{f.name}</h2>
  {#if changed}<button class="btn icon plain" type="button" title="Reset {f.name.toLowerCase()}" aria-label="Reset {f.name.toLowerCase()}" onclick={() => hush.resetFeature(f.id)}><Icon name="arrow-counter-clockwise" size={18} /></button>{/if}
  {#if !f.always}<Switch on={s.on} label={f.name} change={(v) => hush.edit(f.id, 'on', v)} />{/if}
</header>
<p class="about">{f.about}</p>
{#if f.id === 'smooth' && s.on}<p role="status">{smoothing(hush.cam)}</p>{/if}
{#if f.id === 'face' && s.on}<p role="status">{redrawing(hush.cam)}</p>{/if}
{#key f.id}{#if f.view === 'trace'}<Trace name={f.trace!} />{:else if f.view === 'pitch'}<Pitch />{:else if f.view !== 'none'}<Spectrum id={f.id} />{/if}{/key}
{#if f.picks}<div class="picks">{#each f.picks as p (p.label)}<button class={['btn', { lit: !off && Object.entries(p.set).every(([k, v]) => Math.abs(s[k] - v) < 0.01) }]} type="button" onclick={() => hush.pick(f.id, p.set)}>{p.label}</button>{/each}</div>{/if}
<div class="params" bind:this={list}>
  {#each f.params.filter((p) => hush.page !== 'files' || !MIC_ONLY.includes(p.key)) as p (f.id + p.key)}
    <div class={['param', { off, spot: hush.spot === p.key }]} data-key={p.key}>
      {#if 'toggle' in p}
        <div class="line"><h3>{p.label}</h3><Switch on={s[p.key]} label={p.label} change={(v) => hush.edit(f.id, p.key, v)} /></div>
      {:else if 'options' in p}
        <h3>{p.label}</h3>{#if p.options.length > 5}<Select label={p.label} value={s[p.key]} options={p.options} change={(v) => hush.edit(f.id, p.key, v)} />{:else}<Choice value={s[p.key]} options={p.options} label={p.label} change={(v) => hush.edit(f.id, p.key, v)} />{/if}
      {:else}
        <h3>{p.label}</h3><Slider {p} value={s[p.key]} reset={d[p.key]} change={(v) => hush.edit(f.id, p.key, v)} name="{f.name}, {p.label}" />
      {/if}
      {#if p.help}<p>{p.help}</p>{/if}
    </div>
  {/each}
</div>
<style>
  header { display: flex; align-items: center; gap: 8px; min-height: 36px; } h2 { flex: 1; }
  .about { margin: 4px 0 16px; color: var(--soft); text-wrap: pretty; }
  .picks { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin-top: 16px; } .picks .btn { padding: 0 6px; } .picks .lit { border-color: var(--voice); color: var(--voice); }
  .param :global(.select) { display: flex; margin: 6px 0; } .param :global(select) { width: 100%; }
  .params { display: grid; grid-template-columns: repeat(auto-fit, minmax(270px, 1fr)); gap: 18px 32px; margin-top: 20px; }
  .param p { color: var(--soft); font-size: 13px; text-wrap: pretty; }
  .param :global(.choice) { display: flex; margin: 6px 0; }
  .line { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .off h3, .off p { opacity: 0.7; }
  .spot { animation: spot 1.6s ease-out; border-radius: 6px; }
  @keyframes spot { 0%, 40% { background: var(--voice-soft); box-shadow: 0 0 0 8px var(--voice-soft); } }
</style>
