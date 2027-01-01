<script lang="ts">
  let { on, label, change }: { on: boolean; label: string; change: (v: boolean) => void } = $props();
</script>
<button class={{ on }} type="button" role="switch" aria-checked={on} aria-label={label} onclick={(e) => { e.stopPropagation(); change(!on); }}><span></span></button>
<style>
  button { position: relative; width: 36px; height: 20px; padding: 0; border: 0; border-radius: 10px; background: var(--track); flex: none; transition: background 140ms; }
  /* Small to look at, large enough to hit. */
  button::after { content: ''; position: absolute; inset: -10px -6px; }
  span { position: absolute; top: 3px; left: 3px; width: 14px; height: 14px; border-radius: 7px; background: var(--knob); transition: transform 160ms var(--out); }
  .on { background: var(--fill); } .on span { transform: translateX(16px); background: var(--bg); }
</style>
