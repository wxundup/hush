<script lang="ts">
    import Badge from './Badge.svelte'; import CameraBox from './CameraBox.svelte'; import CameraView from './CameraView.svelte'; import Details from './Details.svelte'; import Icon from './Icon.svelte'; import Mixer from './Mixer.svelte'; import Select from './Select.svelte'; import Setup from './Setup.svelte'; import Switch from './Switch.svelte';
  import { doing, lookById } from './look'; import { hush } from './state.svelte';
  const c = $derived(hush.cam), s = $derived(c.status), d = $derived(hush.live.driver), live = $derived(s.phase === 'live' && !s.covered), feature = $derived(lookById[hush.selected]);
  let wipe = $state(0);
  const out = $derived(!c.on ? 'Adds a camera called Hush Camera to Windows, for OBS, Discord and calls.' : c.portError ? c.portError : !s.attached ? 'Connecting to Windows.' : s.used ? '' : 'Pick Hush Camera in OBS, Discord or any call.');
  const cams = $derived([{ value: '', label: c.cameras.list[0] ? `Automatic, ${c.cameras.list[0].name}` : c.cameras.looked ? 'No camera found' : 'Looking for cameras' }, ...c.cameras.list.map((d) => ({ value: d.id, label: d.name })), ...(c.camera && !c.cameras.list.some((d) => d.id === c.camera) ? [{ value: c.camera, label: c.cameras.chosen?.name ?? 'Unplugged camera' }] : [])]);
  const name = $derived(c.cameras.known?.name ?? c.cameras.sheet?.product ?? c.cameras.chosen?.name ?? 'No webcam yet');
  const size = (w: number, h: number) => (h === 1080 || h === 720 || h === 480 || h === 1440 ? `${h}p` : `${w} \u00d7 ${h}`);
</script>
<div class="split">
  <section class="left" aria-label="Picture">
    <div class="screen"><CameraView bind:wipe /></div>
    <div class="bar">
      <Select label="Camera" value={c.camera} options={cams} change={(v) => hush.setCamera({ camera: v })}></Select>
      <button class={['btn', { lit: wipe }]} type="button" aria-pressed={wipe > 0} disabled={!live} onclick={() => (wipe = wipe ? 0 : 0.5)}><Icon name="arrows-left-right" size={18} />Compare</button>
      <button class={['btn icon', { lit: hush.look.mirror }]} type="button" title="Mirror the picture" aria-label="Mirror the picture" aria-pressed={hush.look.mirror as boolean} onclick={() => { hush.remember(true); hush.look.mirror = !hush.look.mirror; hush.apply(); }}><Icon name="flip-horizontal" size={18} /></button>
      {#if live && s.mode}<p>{size(s.mode.w, s.mode.h)} at {Math.round(s.fps)} fps, {Math.round(s.delay)} ms delay</p>{/if}
    </div>
    {#if s.warning}<p class="note warn" role="alert">{s.warning}</p>{/if}
    {#each c.tools.filter((t) => t.sees || t.draws) as t (t.name)}<p class="note"><Icon name="plug" size={18} />{doing(t)}</p>{/each}
    <div class="detail fade">{#if feature}{#key hush.selected}<Details f={feature} />{/key}{:else}<div class="box"><header><Badge dark mark={['circle', 'one']} icon="webcam" size={54} /><h2>{name}</h2></header><CameraBox /></div>{/if}</div>
  </section>
  <aside class="deep" aria-label="Camera settings">
    {#if ['missing', 'installing', 'restart'].includes(d)}<div class="setup"><Setup always camera /></div>
    {:else}<div class="out"><div><h3>Hush Camera</h3>{#if out}<p role="status" class={{ wrong: c.on && c.portError }}>{out}</p>{/if}</div><Switch label="Hush Camera" on={c.on} change={(v) => hush.setCamera({ on: v })} /></div>{/if}
    <div class="rest"><Mixer><button class={['cam', { chosen: !feature }]} type="button" aria-current={!feature} onclick={() => (hush.selected = 'hardware')}><Badge mark={['circle', 'one']} icon="webcam" /><b>{name}</b><span>Webcam</span></button></Mixer></div>
  </aside>
</div>
<style>
  aside { display: flex; flex-direction: column; } .rest { flex: 1; min-height: 0; }
  .screen { flex: none; aspect-ratio: 16 / 9; max-height: 50vh; width: 100%; border-radius: 24px; overflow: hidden; } .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; } .bar > :global(.select) { flex: 0 1 196px; } @media (max-width: 1000px) { .bar > :global(.select) { flex-basis: 170px; } } .bar > :global(.select select) { width: 100%; } .bar p { margin-left: auto; color: var(--soft); }
  .note { display: flex; align-items: center; gap: 8px; color: var(--soft); overflow-wrap: anywhere; } .warn { color: var(--bad); font-weight: 600; } .box { padding: 6px 4px 24px; height: auto; border: 0; background: none; } header { display: flex; align-items: center; gap: 14px; }
  .out { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 15px 20px 11px 18px; border-bottom: 1px solid var(--line); } .out p { color: var(--soft); font-size: 13.5px; text-wrap: pretty; } .out .wrong { color: var(--bad); } .setup { padding: 12px 12px 0; }
  .cam { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 42px; margin-top: 6px; padding: 0 10px 0 8px; border: 0; border-radius: 15px; background: none; color: inherit; font: inherit; text-align: left; } .cam b { flex: 1; overflow: hidden; font-weight: 560; text-overflow: ellipsis; white-space: nowrap; } .cam > span:last-child { color: var(--soft); font-size: 13px; } .cam:hover { background: color-mix(in oklab, var(--raised) 55%, transparent); } .cam.chosen { background: var(--raised); } .chosen b { font-weight: 680; }
</style>
