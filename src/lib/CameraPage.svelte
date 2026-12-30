<script lang="ts">
  import CameraBox from './CameraBox.svelte'; import CameraStage from './CameraStage.svelte'; import Icon from './Icon.svelte'; import Inspector from './Inspector.svelte'; import Mixer from './Mixer.svelte'; import Setup from './Setup.svelte'; import Switch from './Switch.svelte';
  import { hush } from './state.svelte';
  const c = $derived(hush.cam), s = $derived(c.status), d = $derived(hush.live.driver);
  const out = $derived(!c.on ? 'Adds a camera called Hush Camera to Windows, for OBS, Discord and calls.' : c.portError ? c.portError : !s.attached ? 'Connecting to Windows.' : s.used && s.asked ? `In use at ${s.asked[1]}p, ${Math.round(s.sent)} fps.` : 'Pick Hush Camera in OBS, Discord or any call.');
</script>
<div class="page">
  <div class="left"><CameraStage /><div class="detail">{#if hush.feature}<Inspector />{:else}<CameraBox />{/if}</div></div>
  <aside aria-label="Camera settings">
    {#if ['missing', 'installing', 'restart'].includes(d)}<div class="setup"><Setup always camera /></div>
    {:else}<div class="out"><div><h3>Hush Camera</h3><p role="status" class={{ wrong: c.on && c.portError }}>{out}</p></div><Switch label="Hush Camera" on={c.on} change={(v) => hush.setCamera({ on: v })} /></div>{/if}
    <Mixer><button class={['cam', { sel: !hush.feature }]} type="button" aria-current={!hush.feature} onclick={() => hush.open('hardware')}><Icon name="webcam" /><b>This camera</b><span>{s.mode && s.phase === 'live' ? `${s.mode.h}p, ${Math.round(s.fps)} fps` : ''}</span></button></Mixer>
  </aside>
</div>
<style>
  .page { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) clamp(376px, 38%, 480px); border-top: 1px solid var(--line); }
  .left { min-height: 0; overflow-y: auto; scrollbar-gutter: stable; } .detail { padding: 4px 20px 32px; }
  aside { display: flex; flex-direction: column; min-height: 0; padding: 12px 0 0 8px; border-left: 1px solid var(--line); container-type: inline-size; }
  .out { display: flex; align-items: center; justify-content: space-between; gap: 16px; min-height: 52px; margin: 0 12px 10px; padding-bottom: 10px; border-bottom: 1px solid var(--line); } .out p { color: var(--soft); font-size: 13px; } .out .wrong { color: var(--bad); } .setup { margin: 0 12px 12px; }
  .cam { display: grid; grid-template-columns: 20px 1fr auto; align-items: center; gap: 12px; width: 100%; min-height: 42px; padding: 0 12px; border: 0; border-radius: 8px; background: none; color: inherit; font: inherit; text-align: left; } .cam:hover { background: var(--panel); } .sel, .sel:hover { background: var(--raised); } .cam b { font-weight: 600; } .cam span { color: var(--soft); font-size: 13px; }
</style>
