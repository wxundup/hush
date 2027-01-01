<script lang="ts">
  import Icon from './Icon.svelte'; import Row from './Row.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { search } from './schema'; import { MIC_ONLY, hush } from './state.svelte';
  let { children }: { children?: import('svelte').Snippet } = $props();
  let q = $state(''), saving = $state(false), name = $state(''), find = $state<HTMLInputElement>();
  const files = $derived(hush.page === 'files'), cam = $derived(hush.page === 'camera'), all = $derived(hush.catalog); const shown = (id: string) => !files || !MIC_ONLY.includes(id);
  const found = $derived(search(q, all.features)?.filter((r) => shown(r.f.id)));
  const options = $derived([...(hush.preset ? [] : [{ value: '', label: files ? 'Tuned to this file' : 'My settings' }]), ...hush.presetList.map((p) => ({ value: p.id, label: p.id === hush.presetId && hush.changed ? `${p.name}, changed` : p.name }))]);
  async function store(e: SubmitEvent) { e.preventDefault(); if (await hush.savePreset(name)) saving = false; }
</script>
<svelte:window onkeydown={(e) => { if (e.ctrlKey && e.key === 'f') { e.preventDefault(); find?.focus(); find?.select(); } }} />
<div class="mixer">
  <div class="top">
    <label class="search"><Icon name="magnifying-glass" size={18} /><input type="search" bind:this={find} bind:value={q} placeholder="Find a setting" aria-label="Find a setting" title="Ctrl + F" onkeydown={(e) => { if (e.key === 'Escape') q = ''; if (e.key === 'Enter' && found?.[0]) hush.open(found[0].f.id, found[0].params[0]?.key ?? ''); }} /></label>
    {#if !files}<label class="all">{cam ? 'Improve picture' : 'Clean voice'}{#if cam}<Switch label="Improve my picture" on={hush.cam.improve} change={(v) => hush.setCamera({ improve: v })} />{:else}<Switch label="Clean my voice" on={hush.live.on} change={(v) => hush.setOn(v)} />{/if}</label>{/if}
  </div>
  <div class="top">
    {#if saving}
      <!-- svelte-ignore a11y_autofocus -->
      <form onsubmit={store}><input class="box" bind:value={name} placeholder="Preset name" aria-label="Preset name" maxlength="40" autofocus onkeydown={(e) => e.key === 'Escape' && (saving = false)} /><button class="btn main" disabled={!name.trim()}>Save</button><button class="btn plain" type="button" onclick={() => (saving = false)}>Cancel</button></form>
    {:else}
      <Select label="Preset" value={hush.preset?.id ?? ''} {options} change={(v) => { const p = hush.presetList.find((p) => p.id === v); if (p) hush.usePreset(p); }} />
      <button class="btn icon plain" type="button" title="Save as a preset" aria-label="Save as a preset" onclick={() => { name = hush.preset?.mine ? hush.preset.name : ''; saving = true; }}><Icon name="floppy-disk" /></button>
      {#if hush.preset?.mine}<button class="btn icon plain" type="button" title="Delete this preset" aria-label="Delete this preset" onclick={() => hush.deletePreset(hush.preset!.id)}><Icon name="trash" /></button>{/if}
      <button class="btn icon plain" type="button" title="Undo (Ctrl+Z)" aria-label="Undo" disabled={!hush.canUndo} onclick={() => hush.undo()}><Icon name="arrow-counter-clockwise" /></button>
    {/if}
  </div>
  <div class={['list', { bypass: cam ? !hush.cam.improve : !files && !hush.live.on }]}>
    {#if found}
      {#each found as r (r.f.id)}<Row f={r.f} params={r.params} />{:else}<p class="none">Nothing matches “{q}”. Try a word like {cam ? 'dark, blurry, zoom or skin' : 'echo, louder, bass or shouting'}.</p>{/each}
    {:else}
      {@render children?.()}
      <div class="strength" title="Turns everything below up or down together"><span>Overall strength</span><Slider p={{ key: 's', label: 'Overall strength', help: '', min: 0, max: 1, step: 0.01, unit: '%', percent: true }} compact value={hush.sound.strength} reset={1} change={(v) => hush.setStrength(v)} /><span class="pct">{Math.round(hush.sound.strength * 100)}%</span></div>
      {#each all.groups as g (g)}<h3>{g}</h3>{#each all.features.filter((f) => f.group === g && shown(f.id)) as f (f.id)}<Row {f} />{/each}{/each}
    {/if}
  </div>
</div>
<style>
  .mixer { display: flex; flex-direction: column; height: 100%; padding: 14px 0 0 8px; container-type: inline-size; } .top { display: flex; align-items: center; gap: 6px; padding: 0 20px 8px 8px; } .top > :global(.select) { flex: 1; } .top > :global(.select select) { width: 100%; } form { flex: 1; display: flex; gap: 6px; min-width: 0; } form .box { flex: 1; }
  .search { flex: 1; display: flex; align-items: center; gap: 8px; min-width: 0; height: 36px; padding: 0 12px; border-radius: 11px; background: var(--well); color: var(--soft); } .search:focus-within { outline: 2px solid var(--ink); }
  .search input { flex: 1; min-width: 0; border: 0; outline: none; background: none; color: var(--ink); font: inherit; } input::placeholder { color: var(--faint); opacity: 1; } .all { display: flex; align-items: center; gap: 12px; margin-left: 12px; font-weight: 620; white-space: nowrap; }
  .list { flex: 1; min-height: 0; overflow-y: auto; padding: 2px 0 20px; border-top: 1px solid var(--line); margin-left: -8px; padding-left: 8px; scrollbar-gutter: stable; } h3 { padding: 16px 8px 5px; color: var(--soft); font-size: 13.5px; font-weight: 560; }
  .strength { display: grid; grid-template-columns: minmax(158px, 0.7fr) minmax(0, 1fr) 62px 38px; align-items: center; gap: 10px; min-height: 44px; margin-top: 4px; padding: 0 10px 0 8px; font-weight: 620; } .pct { text-align: right; }
  @container (min-width: 490px) { .strength { grid-template-columns: minmax(166px, 0.7fr) minmax(0, 1fr) 62px 70px 38px; } }
  .bypass :global(.row), .bypass .strength { opacity: 0.6; } .none { padding: 24px 12px; color: var(--soft); }
</style>
