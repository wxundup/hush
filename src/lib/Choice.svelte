<script lang="ts">
  let { value, options, label, change, small = false }: { value: string; options: { value: string; label: string }[]; label: string; change: (v: string) => void; small?: boolean } = $props();
  function key(e: KeyboardEvent) {
    const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (!d) return;
    e.preventDefault(); e.stopPropagation(); const i = options.findIndex((o) => o.value === value); const n = options[(i + d + options.length) % options.length];
    change(n.value); const el = e.currentTarget as HTMLElement; requestAnimationFrame(() => el.querySelector<HTMLElement>('[aria-checked=true]')?.focus());
  }
</script>
<div class={['choice', { small }]} role="radiogroup" aria-label={label} tabindex="-1" onkeydown={key}>
  {#each options as o (o.value)}<button type="button" role="radio" aria-checked={o.value === value} tabindex={o.value === value ? 0 : -1} onclick={(e) => { e.stopPropagation(); change(o.value); }}>{o.label}</button>{/each}
</div>
<style>
  .choice { display: inline-flex; padding: 3px; border-radius: 8px; background: var(--well); }
  button { flex: 1; height: 30px; padding: 0 12px; border: 0; border-radius: 5px; background: none; color: var(--soft); font: inherit; font-weight: 530; white-space: nowrap; transition: background 120ms, color 120ms; }
  button:hover { color: var(--ink); }
  button[aria-checked='true'] { background: var(--hover); color: var(--ink); } :global([data-light]) button[aria-checked='true'] { background: #fff; }
  .small button { height: 24px; padding: 0 8px; font-size: 13px; }
</style>
