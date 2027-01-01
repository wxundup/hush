<script lang="ts">
  import { hush } from './state.svelte'; import { themes } from './themes';
  const at = $derived(Math.max(0, themes.findIndex((t) => t.id === hush.prefs.color)));
  function key(e: KeyboardEvent) {
    const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (!d) return; e.preventDefault(); const el = e.currentTarget as HTMLElement;
    hush.setPrefs({ color: themes[(at + d + themes.length) % themes.length].id }); requestAnimationFrame(() => el.querySelector<HTMLElement>('[aria-checked=true]')?.focus());
  }
</script>
<div class="themes" role="radiogroup" aria-label="Theme" tabindex="-1" onkeydown={key}>
  <div class="all" role="presentation">{#each themes as t, i (t.id)}<button type="button" role="radio" aria-checked={i === at} tabindex={i === at ? 0 : -1} onclick={() => hush.setPrefs({ color: t.id })}><svg viewBox="0 0 56 56" aria-hidden="true"><circle cx="28" cy="28" r="27" fill={t.ground} stroke="var(--track)" /><path d="M28 9a19 19 0 0 1 0 38z" fill={t.panel} /><circle cx="28" cy="28" r="8" fill={t.voice} /></svg>{t.name}</button>{/each}</div>
</div>
<style>
  .themes { container-type: inline-size; margin: 0 -8px; } .all { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 4px; } @container (max-width: 440px) { .all { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  button { display: grid; justify-items: center; gap: 6px; padding: 10px 4px 8px; border: 2px solid transparent; border-radius: 16px; background: none; color: var(--ink); font: inherit; font-weight: 560; transition: background 120ms; } button:hover { background: color-mix(in oklab, var(--raised) 60%, transparent); } [aria-checked='true'] { border-color: var(--ink); font-weight: 680; } svg { width: 56px; height: 56px; }
</style>
