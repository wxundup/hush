<script lang="ts">
  import Icon from './Icon.svelte'; import { begin, clock } from './draw'; import { pretty } from './keys'; import { hush } from './state.svelte';
  const f = $derived(hush.frame), st = $derived(hush.live.status), mute = $derived(hush.live.mute), c = $derived(hush.cam.status);
  let canvas = $state<HTMLCanvasElement>()!, w = $state(0);
  const hint = (name: string, key: string) => (key ? `${name}, ${pretty(key)}` : name);
  const size = (v: number) => Math.pow(Math.max(0, ((v > 1e-5 ? 20 * Math.log10(v) : -100) + 60) / 60), 1.2);
  // One thin line: how loud you are going out, and how far the peaks reach.
  $effect(() => {
    hush.frame; hush.prefs.theme; if (!canvas || !w) return; const { g, h, p } = begin(canvas); let a = 0, b = 0; for (const s of hush.steps.slice(-12)) { a = Math.max(a, s[0]); b = Math.max(b, s[1]); }
    const y = Math.round(h / 2) - 2; g.fillStyle = p.track; g.fillRect(0, y, w, 4); if (mute || f?.held) return; const x = size(b) * w; g.fillStyle = p.voice; g.fillRect(0, y, x, 4); if (a > 0.985) { g.fillStyle = p.bad; g.fillRect(w - 6, y, 6, 4); }
  });
  const text = $derived(st.error ? 'Your microphone is not working' : f?.mutedTalk ? 'You are talking, but you are muted' : mute ? 'Nobody hears you' : f?.held ? (hush.prefs.talk === 'talk' ? (hush.prefs.talkKey ? `Hold ${pretty(hush.prefs.talkKey)} to talk` : 'Waiting for your talk button') : 'Held') : f?.silent ? 'Your microphone sends silence' : '');
</script>
<footer aria-label="Always in reach">
  <button class={['btn mute', { hot: mute, alarm: f?.mutedTalk }]} type="button" aria-pressed={mute} title={hint(mute ? 'Unmute' : 'Mute', hush.prefs.muteKey)} onclick={() => hush.setMute(!mute)}><Icon name={mute ? 'microphone-slash' : 'microphone'} />{mute ? 'Unmute' : 'Mute'}</button>
  <div class="meter" bind:clientWidth={w}>{#if text}<p role="status" class={{ bad: st.error || mute || f?.silent }}>{text}</p>{:else}<canvas bind:this={canvas} aria-hidden="true"></canvas>{/if}</div>
  <button class={['btn', { hot: c.covered }]} type="button" aria-pressed={c.covered} title={hint(c.covered ? 'Uncover my camera' : 'Cover my camera', hush.prefs.coverKey)} onclick={() => hush.act('cover')}><Icon name={c.covered ? 'video-camera-slash' : 'video-camera'} /><span>{c.covered ? 'Uncover camera' : 'Cover camera'}</span></button>
  <button class="btn" type="button" title="{hint('Save the last 30 seconds', hush.prefs.replayKey)}. Hush always keeps the last half minute in memory, and only writes it to disk when you press this." onclick={() => hush.act('replay')}><Icon name="clock-counter-clockwise" /><span>Save last 30 s</span></button>
  <button class={['btn rec', { hot: f?.file != null }]} type="button" disabled={!st.running && f?.file == null} title={hint(f?.file != null ? 'Stop recording' : 'Record your clean voice and your sounds', hush.prefs.recordKey)} onclick={() => hush.act('record')}><Icon name={f?.file != null ? 'stop' : 'record'} />{f?.file != null ? clock(f.file) : 'Record'}</button>
</footer>
<style>
  footer { grid-column: 1 / -1; display: flex; align-items: center; gap: 8px; height: 60px; padding: 0 12px 0 10px; border-top: 1px solid var(--line); background: var(--side); } .btn { height: 40px; } .rec { min-width: 104px; } .mute { width: 176px; }
  .alarm { animation: beat 500ms ease-in-out infinite alternate; } @keyframes beat { to { background: var(--bad); } }
  .meter { flex: 1; min-width: 40px; height: 40px; margin: 0 16px 0 12px; } canvas { width: 100%; height: 100%; display: block; } .meter p { line-height: 40px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .bad { color: var(--bad); }
  @media (max-width: 1000px) { .mute { width: 112px; } .btn:not(.rec) span { display: none; } .btn:not(.rec, .mute) { width: 44px; padding: 0; } }
</style>
