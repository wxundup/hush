<script lang="ts">
  let { on, label, change, big = false }: { on: boolean; label: string; change: (v: boolean) => void; big?: boolean } = $props();
</script>
<button class={{ big, on }} type="button" role="switch" aria-checked={on} aria-label={label} onclick={(e) => { e.stopPropagation(); change(!on); }}><span></span></button>
<style>
  button { position: relative; width: 36px; height: 22px; padding: 0; border: 0; border-radius: 11px; background: var(--track); flex: none; transition: background 140ms; }
  /* Small to look at, large enough to hit. */
  button::after { content: ''; position: absolute; inset: -9px -6px; }
  span { position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 8px; background: var(--knob); transition: transform 160ms cubic-bezier(0.2, 0.8, 0.2, 1); }
  .on { background: var(--voice); }
  .on span { transform: translateX(14px); background: var(--on-voice); }
  .big { width: 48px; height: 28px; border-radius: 14px; }
  .big span { width: 22px; height: 22px; border-radius: 11px; }
  .big.on span { transform: translateX(20px); }
</style>
