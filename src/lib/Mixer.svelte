<script lang="ts">
  import Icon from './Icon.svelte'; import Row from './Row.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte';
  import { search } from './schema'; import { MIC_ONLY, hush } from './state.svelte';
  let q = $state(''); let saving = $state(false); let name = $state(''); let find = $state<HTMLInputElement>();
  let { children }: { children?: import('svelte').Snippet } = $props(); const files = $derived(hush.page === 'files'), cam = $derived(hush.page === 'camera'), all = $derived(hush.catalog); const shown = (id: string) => !files || !MIC_ONLY.includes(id);
  const found = $derived(search(q, all.features)?.filter((r) => shown(r.f.id)));
  const options = $derived([...(hush.preset ? [] : [{ value: '', label: files ? 'Tuned to this file' : 'My settings' }]), ...hush.presetList.map((p) => ({ value: p.id, label: p.id === hush.presetId && hush.changed ? `${p.name}, changed` : p.name }))]);
  async function store(e: SubmitEvent) { e.preventDefault(); if (await hush.savePreset(name)) saving = false; }
</script>
<svelte:window onkeydown={(e) => { if (e.ctrlKey && e.key === 'f') { e.preventDefault(); find?.focus(); find?.select(); } }} />
<div class="top">
  {#if saving}
    <!-- svelte-ignore a11y_autofocus -->
    <form onsubmit={store}><input class="field" bind:value={name} placeholder="Preset name" aria-label="Preset name" maxlength="40" autofocus onkeydown={(e) => e.key === 'Escape' && (saving = false)} /><button class="btn main" disabled={!name.trim()}>Save</button><button class="btn plain" type="button" onclick={() => (saving = false)}>Cancel</button></form>
  {:else}
    <Select label="Preset" value={hush.preset?.id ?? ''} {options} change={(v) => { const p = hush.presetList.find((p) => p.id === v); if (p) hush.usePreset(p); }} />
    <button class="btn icon plain" type="button" title="Save as a preset" aria-label="Save as a preset" onclick={() => { name = hush.preset?.mine ? hush.preset.name : ''; saving = true; }}><Icon name="floppy-disk" size={18} /></button>
    {#if hush.preset?.mine}<button class="btn icon plain" type="button" title="Delete this preset" aria-label="Delete this preset" onclick={() => hush.deletePreset(hush.preset!.id)}><Icon name="trash" size={18} /></button>{/if}
    <button class="btn icon plain" type="button" title="Undo (Ctrl+Z)" aria-label="Undo" disabled={!hush.canUndo} onclick={() => hush.undo()}><Icon name="arrow-counter-clockwise" size={18} /></button>
  {/if}
  <label class="search"><Icon name="magnifying-glass" size={18} /><input type="search" bind:this={find} bind:value={q} placeholder="Find a setting" aria-label="Find a setting" onkeydown={(e) => { if (e.key === 'Escape') q = ''; if (e.key === 'Enter' && found?.[0]) hush.open(found[0].f.id, found[0].params[0]?.key ?? ''); }} /></label>
</div>
<div class="strength"><span>Overall strength</span><Slider p={{ key: 's', label: 'Overall strength', help: '', min: 0, max: 1, step: 0.01, unit: '%', percent: true }} compact value={hush.sound.strength} reset={1} change={(v) => hush.setStrength(v)} /></div>
<div class={['list', { bypass: cam ? !hush.cam.improve : !files && !hush.live.on }]}>
  {#if found}
    {#each found as r (r.f.id)}<Row f={r.f} params={r.params} />{:else}<p class="none">Nothing matches “{q}”. Try a word like {cam ? 'dark, blurry, zoom or skin' : 'echo, louder, bass or shouting'}.</p>{/each}
  {:else}
    {@render children?.()}
    {#each all.groups as g (g)}<h3>{g}</h3>{#each all.features.filter((f) => f.group === g && shown(f.id)) as f (f.id)}<Row {f} />{/each}{/each}
  {/if}
</div>
<style>
  .top { display: flex; align-items: center; gap: 4px; padding: 0 12px 4px; } .top > :global(.select) { width: 210px; } .top > :global(.select select) { width: 100%; } form { display: flex; gap: 6px; }
  .field { width: 180px; height: 36px; padding: 0 10px; border: 1px solid var(--line); border-radius: 8px; background: var(--well); color: var(--ink); font: inherit; }
  .search { flex: 1; display: flex; align-items: center; gap: 8px; max-width: 260px; min-width: 120px; height: 36px; margin-left: auto; padding: 0 10px; border-radius: 8px; background: var(--well); color: var(--soft); } .search:focus-within { outline: 2px solid var(--voice); }
  .search input { flex: 1; min-width: 0; border: 0; outline: none; background: none; color: var(--ink); font: inherit; } input::placeholder { color: var(--faint); }
  .strength { display: grid; grid-template-columns: 174px minmax(0, 1fr); align-items: center; gap: 12px; padding: 4px 142px 8px 12px; font-weight: 600; }
  .list { flex: 1; min-height: 0; overflow-y: auto; padding-bottom: 16px; scrollbar-gutter: stable; } h3 { padding: 12px 12px 4px; color: var(--soft); } h3:first-child { padding-top: 4px; }
  .bypass { opacity: 0.55; } .none { padding: 24px 12px; color: var(--soft); }
  @container (max-width: 560px) { .strength { grid-template-columns: 164px minmax(0, 1fr); padding-right: 60px; } .top > :global(.select) { width: 170px; } }
  @container (max-width: 420px) { .strength { grid-template-columns: 152px minmax(0, 1fr); gap: 8px; padding-right: 56px; } .top > :global(.select) { width: 140px; } }
</style>
