<script lang="ts">
  let { on, label, change }: { on: boolean; label: string; change: (v: boolean) => void } = $props();
</script>
<button class={{ on }} type="button" role="switch" aria-checked={on} aria-label={label} onclick={(e) => { e.stopPropagation(); change(!on); }}><span></span></button>
<style>
  button { position: relative; width: 38px; height: 22px; padding: 0; border: 0; border-radius: 11px; background: var(--track); flex: none; transition: background 140ms; }
  /* Small to look at, large enough to hit. */
  button::after { content: ''; position: absolute; inset: -10px -6px; }
  span { position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--ink); transition: transform 160ms var(--out); }
  .on { background: var(--fill); } .on span { transform: translateX(16px); background: var(--knob); }
</style>
