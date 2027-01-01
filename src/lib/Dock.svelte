<script lang="ts">
  import Icon from './Icon.svelte'; import { begin, clock } from './draw'; import { pretty } from './keys'; import { hush } from './state.svelte';
  const f = $derived(hush.frame), st = $derived(hush.live.status), mute = $derived(hush.live.mute), c = $derived(hush.cam.status);
  let canvas = $state<HTMLCanvasElement>()!, w = $state(0);
  const hint = (name: string, key: string) => (key ? `${name}, ${pretty(key)}` : name);
  const size = (v: number) => Math.pow(Math.max(0, ((v > 1e-5 ? 20 * Math.log10(v) : -100) + 60) / 60), 1.2);
  // How loud you are going out, in dots that fill up. The last ones turn red when your mic overloads.
  $effect(() => {
    hush.frame; hush.prefs.theme; if (!canvas || !w) return; const { g, h, p } = begin(canvas); let a = 0, b = 0; for (const s of hush.steps.slice(-12)) { a = Math.max(a, s[0]); b = Math.max(b, s[1]); }
    const n = Math.max(8, Math.min(44, Math.floor(w / 15))), x = size(b) * n; for (let i = 0; i < n; i++) { const on = Math.min(1, Math.max(0, x - i)), hot = a > 0.985 && i > n - 4; g.fillStyle = hot ? p.bad : on ? p.pick : p.track; g.beginPath(); g.arc(((i + 0.5) * w) / n, h / 2, 2.5 + 3 * (hot ? 1 : on), 0, 7); g.fill(); }
  });
  const text = $derived(st.error ? 'Your microphone is not working' : f?.mutedTalk ? 'You are talking, but you are muted' : mute ? 'Nobody hears you' : f?.held ? (hush.prefs.talk === 'talk' ? (hush.prefs.talkKey ? `Hold ${pretty(hush.prefs.talkKey)} to talk` : 'Waiting for your talk button') : 'Held') : f?.silent ? 'Your microphone sends silence' : '');
</script>
<footer aria-label="Always in reach">
  <button class={['round mute', { hot: mute, alarm: f?.mutedTalk }]} type="button" aria-pressed={mute} title={hint(mute ? 'Unmute' : 'Mute', hush.prefs.muteKey)} onclick={() => hush.setMute(!mute)}><i><Icon name={mute ? 'microphone-slash' : 'microphone'} size={28} /></i>{mute ? 'Unmute' : 'Mute'}</button>
  <div class="meter" bind:clientWidth={w}>{#if text}<p role="status" class={{ bad: st.error || mute || f?.silent }}>{text}</p>{:else}<canvas bind:this={canvas} aria-hidden="true"></canvas>{/if}</div>
  <button class={['round', { hot: c.covered }]} type="button" aria-pressed={c.covered} title={hint(c.covered ? 'Uncover my camera' : 'Cover my camera', hush.prefs.coverKey)} onclick={() => hush.act('cover')}><i><Icon name={c.covered ? 'video-camera-slash' : 'video-camera'} /></i><span>{c.covered ? 'Uncover camera' : 'Cover camera'}</span></button>
  <button class="round" type="button" title="{hint('Save the last 30 seconds', hush.prefs.replayKey)}. Hush always keeps the last half minute in memory, and only writes it to disk when you press this." onclick={() => hush.act('replay')}><i><Icon name="clock-counter-clockwise" /></i><span>Save last 30 s</span></button>
  <button class={['round rec', { hot: f?.file != null }]} type="button" disabled={!st.running && f?.file == null} title={hint(f?.file != null ? 'Stop recording' : 'Record your clean voice and your sounds', hush.prefs.recordKey)} onclick={() => hush.act('record')}><i>{#if f?.file != null}<Icon name="stop" />{:else}<b></b>{/if}</i>{f?.file != null ? clock(f.file) : 'Record'}</button>
</footer>
<style>
  footer { grid-column: 1 / -1; display: flex; align-items: center; gap: 20px; height: 84px; padding: 0 22px 0 16px; }
  .round { display: flex; align-items: center; gap: 10px; flex: none; padding: 0; border: 0; border-radius: 30px; background: none; color: var(--ink); font: inherit; font-weight: 600; white-space: nowrap; } i { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: var(--panel); color: #fff; transition: background 120ms, transform 160ms var(--out); } .round:hover:not(:disabled) i { background: color-mix(in oklab, var(--panel) 86%, #fff); } .round:active:not(:disabled) i { transform: scale(0.94); } .round:disabled { opacity: 0.5; cursor: default; }
  .mute { gap: 14px; width: 180px; font-size: 18px; font-weight: 700; letter-spacing: -0.01em; } .mute i { width: 60px; height: 60px; } .hot i, .hot:hover:not(:disabled) i { background: var(--bad-fill); color: #fff; } .rec { min-width: 106px; } b { width: 16px; height: 16px; border-radius: 50%; background: oklch(0.68 0.16 25); }
  .alarm i { animation: beat 420ms ease-in-out infinite alternate; } @keyframes beat { to { box-shadow: 0 0 0 7px var(--bad-fill); } }
  .meter { flex: 1; min-width: 40px; height: 40px; } canvas { width: 100%; height: 100%; display: block; } .meter p { overflow: hidden; font-weight: 600; line-height: 40px; text-overflow: ellipsis; white-space: nowrap; } .bad { color: var(--bad); }
  @media (max-width: 1000px) { footer { gap: 12px; padding: 0 14px 0 10px; } .mute { width: 150px; } .round span { display: none; } }
</style>
