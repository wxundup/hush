<script lang="ts">
  import Icon from './Icon.svelte'; import { shapes, type Mark } from './shapes';
  /** `dark` turns it around for orange ground: a blue shape with a colored icon. */
  let { mark, icon, size = 30, off = false, dark = false }: { mark: Mark; icon: string; size?: number; off?: boolean; dark?: boolean } = $props();
</script>
<span class={['badge', { off, dark }]} style="--tint:var(--{mark[1]});width:{size}px;height:{size}px" aria-hidden="true"><svg viewBox="-50 -50 100 100"><path d={shapes[mark[0]]} /></svg><Icon name={icon} size={Math.round(size * 0.56)} bold /></span>
<style>
  .badge { position: relative; display: grid; place-items: center; flex: none; color: var(--on-tint); } .badge > :global(.icon) { position: relative; } svg { position: absolute; inset: 0; width: 100%; height: 100%; fill: var(--tint); transition: fill 160ms; }
  .dark { color: var(--tint); } .dark svg { fill: var(--panel); } .off { color: var(--soft); } .off svg { fill: var(--raised); } .off.dark { color: var(--ink); }
</style>
