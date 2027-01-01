<script lang="ts">
  import { pretty } from './keys'; import { hush } from './state.svelte';
  /** `single` takes one key or mouse button to hold, instead of a combination. */
  let { value, label, change, single = false }: { value: string; label: string; change: (v: string) => void; single?: boolean } = $props();
  let catching = $state(false);
  function key(e: KeyboardEvent) {
    if (!catching) return; if (e.key === 'Tab' && !single) { catching = false; return; } e.preventDefault(); e.stopPropagation();
    if (e.key === 'Escape') { catching = false; return; }
    if (single) { if (e.code) { catching = false; change(e.code); } return; }
    if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return;
    const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift'].filter(Boolean);
    if (!mods.length && !/^(F\d+|Numpad.+)$/.test(e.code)) { hush.say('Add Ctrl, Alt or Shift, or use an F key or the number pad, so normal typing keeps working.'); return; }
    catching = false; change([...mods, e.code].join('+'));
  }
  function mouse(e: MouseEvent) { const b = { 1: 'Mouse3', 3: 'Mouse4', 4: 'Mouse5' }[e.button]; if (catching && single && b) { e.preventDefault(); catching = false; change(b); } }
</script>
<span class="keys"><button class={['btn', { catching }]} type="button" aria-label="{label} shortcut, {value ? pretty(value) : 'not set'}" onclick={(e) => { if (e.detail || !catching) catching = !catching; }} onkeydown={key} onmousedown={mouse} onblur={() => (catching = false)}>{catching ? (single ? 'Press a key' : 'Press the keys') : value ? pretty(value) : 'Set shortcut'}</button>
  {#if value}<button class="btn plain" type="button" aria-label="Clear the {label} shortcut" onclick={() => change('')}>Clear</button>{/if}</span>
<svelte:window onmouseup={(e) => { if (single && e.button > 2) e.preventDefault(); }} />
<style>.keys { display: flex; flex: none; } .catching, .catching:hover:not(:disabled) { border-color: var(--ink); background: var(--well); }</style>
