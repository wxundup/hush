<script lang="ts">
  import Badge from './Badge.svelte'; import CameraView from './CameraView.svelte'; import Icon from './Icon.svelte'; import Monitor from './Monitor.svelte'; import Pads from './Pads.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { hush } from './state.svelte'; import { effects, voiceName, voices, isOn, wear, wearEffect } from './voices';
  const c = $derived(hush.cam), s = $derived(c.status), show = $derived(hush.peek || s.used || s.covered), st = $derived(hush.live.status), e = $derived(hush.mic.effect);
  const preset = $derived(hush.presets.find((p) => p.id === hush.prefs.preset)), voice = $derived(voices.find(isOn)?.id ?? ''), look = $derived(hush.looks.find((p) => p.id === hush.lookPreset));
  const sounds = $derived([...(preset ? [] : [{ value: '', label: 'My settings' }]), ...hush.presets.map((p) => ({ value: p.id, label: p.name }))]);
</script>
<div class="live">
  <section class="cam" aria-label="Camera">
    <div class="screen">{#if show}<CameraView />{:else}<div class="dark deep"><Badge mark={['circle', 'one']} icon="video-camera" size={72} /><h2>{c.cameras.list.length || !c.cameras.looked ? 'Your camera is off' : 'No camera found'}</h2><p>{c.on ? 'It starts by itself when an app uses Hush Camera.' : 'Switch on Hush Camera on the Camera page to use it in OBS, Discord and calls.'}</p><button class="btn" type="button" onclick={() => (hush.peek = true)}>Show my camera</button></div>{/if}</div>
    <div class="bar"><Select label="Camera look" value={look?.id ?? ''} options={[...(look ? [] : [{ value: '', label: 'My look' }]), ...hush.looks.map((p) => ({ value: p.id, label: p.name }))]} change={(v) => { const p = hush.looks.find((p) => p.id === v); if (p) hush.useLook(p); }} />
      <label>Improve picture<Switch label="Improve my picture" on={c.improve} change={(v) => hush.setCamera({ improve: v })} /></label>
      {#if s.used && s.asked}<p>{s.asked[1]}p at {Math.round(s.sent)} fps</p>{:else if hush.peek && !s.covered}<button class="btn plain" type="button" onclick={() => (hush.peek = false)}>Hide camera</button>{/if}</div>
  </section>
  <section class="voice deep" aria-label="Voice">
    <div class="wave"><Monitor /></div>
    <div class="set"><Badge mark={['circle', 'one']} icon="waveform" /><h3>Clean voice</h3><Switch label="Clean my voice" on={hush.live.on} change={(v) => hush.setOn(v)} /></div>
    <div class="set"><Badge mark={['square', 'two']} icon="sliders-horizontal" /><h3>Preset</h3><Select label="Voice preset" value={preset?.id ?? ''} options={sounds} change={(v) => { const p = hush.presets.find((p) => p.id === v); if (p) hush.usePreset(p); }} /></div>
    <div class="set"><Badge mark={['clover', 'four']} icon="mask-happy" /><h3>Voice changer</h3><Select label="Voice changer" value={voice} options={[...(voice ? [] : [{ value: '', label: voiceName() }]), ...voices.map((v) => ({ value: v.id, label: v.set ? v.label : 'Off' }))]} change={(v) => { const o = voices.find((o) => o.id === v); if (o) wear(o); }} /></div>
    <div class="set"><Badge mark={['cookie', 'three']} icon="radio" /><h3>Effect</h3><Select label="Effect" value={e.on ? e.kind : ''} options={[{ value: '', label: 'Off' }, ...effects.map((x) => ({ value: x.id, label: x.label }))]} change={(v) => wearEffect(v || e.kind)} /></div>
    <div class="set"><Badge mark={['circle', 'one']} icon="gauge" /><h3>Strength</h3><div class="wide"><Slider p={{ key: 's', label: 'Strength', help: '', min: 0, max: 1, step: 0.01, unit: '%', percent: true }} value={hush.mic.strength} change={(v) => hush.setStrength(v)} /></div></div>
  </section>
  <section class="play" aria-label="Sounds"><header><h2>Sounds</h2><button class="btn plain" type="button" disabled={!hush.frame?.playing.length} onclick={() => hush.act('stopSounds')}><Icon name="stop" size={18} />Stop all</button></header><Pads /></section>
</div>
<style>
  .live { height: 100%; display: grid; grid-template: auto minmax(0, 1fr) / minmax(0, 1fr) clamp(330px, 36.5%, 470px); gap: 14px 18px; padding: 12px 12px 0 6px; }
  .cam { display: flex; flex-direction: column; gap: 10px; min-width: 0; } .screen { flex: 1 0 auto; width: 100%; aspect-ratio: 16 / 9; max-height: 60vh; border-radius: 24px; overflow: hidden; } .dark { height: 100%; display: grid; place-content: center; justify-items: center; gap: 8px; padding: 24px; text-align: center; } .dark p { max-width: 40ch; color: var(--soft); text-wrap: pretty; } .dark .btn { margin-top: 8px; }
  .bar { display: flex; align-items: center; gap: 20px; min-height: 36px; } .bar > :global(.select) { flex: 0 1 200px; } .bar :global(select) { width: 100%; } label { display: flex; align-items: center; gap: 10px; font-weight: 560; white-space: nowrap; } .bar > :global(:last-child:not(label)) { margin-left: auto; } .bar p { color: var(--soft); white-space: nowrap; }
  .voice { display: flex; flex-direction: column; gap: 7px; padding: 0 16px 14px; border-radius: 24px; overflow: hidden; } .wave { flex: 1 1 72px; min-height: 72px; overflow: hidden; margin: 0 -16px; } .set { display: grid; grid-template-columns: 30px 108px minmax(0, 1fr); align-items: center; gap: 0 10px; min-height: 36px; } .set :global(.select) { display: flex; } .set :global(select) { width: 100%; } .set > :global([role='switch']) { justify-self: end; } h3 { font-weight: 560; }
  .play { grid-column: 1 / -1; min-height: 0; overflow-y: auto; scrollbar-gutter: stable; } header { display: flex; align-items: center; justify-content: space-between; height: 36px; margin-bottom: 8px; }
  @media (max-width: 1000px) { .bar { gap: 12px; } .set { grid-template-columns: 30px 100px minmax(0, 1fr); } }
</style>
