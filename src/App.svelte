<script lang="ts">
  import Board from './lib/Board.svelte'; import CameraPage from './lib/CameraPage.svelte'; import Dock from './lib/Dock.svelte'; import FilePage from './lib/FilePage.svelte'; import Icon from './lib/Icon.svelte'; import LivePage from './lib/LivePage.svelte'; import Settings from './lib/Settings.svelte'; import VoicePage from './lib/VoicePage.svelte';
  import { hush } from './lib/state.svelte';
  hush.start();
  const pages = [['live', 'Live', 'broadcast'], ['sound', 'Voice', 'microphone'], ['camera', 'Camera', 'video-camera'], ['board', 'Sounds', 'music-notes'], ['files', 'Files', 'file-audio'], ['settings', 'Settings', 'gear-six']] as const;
  const f = $derived(hush.frame), st = $derived(hush.live.status), c = $derived(hush.cam.status), up = $derived(hush.update);
  const busy = $derived(hush.files.find((x) => x.state === 'loading' || x.state === 'cleaning')), playing = $derived(hush.live.sounds.find((s) => s.id === f?.playing[0]?.[0]));
  /** What each part is doing, readable from any page. */
  const state = $derived({
    live: st.error ? '' : st.output !== 'hush' || hush.live.driver !== 'attached' ? 'Not connected yet' : f?.usbStreaming ? 'An app is listening' : 'No app is listening',
    sound: st.error ? 'No sound' : hush.live.mute ? 'Muted' : !hush.live.on ? 'Cleaning off' : (hush.preset && hush.page !== 'camera' && hush.page !== 'files' ? hush.preset.name : (hush.presets.find((p) => p.id === hush.prefs.preset)?.name ?? 'My settings')),
    camera: c.covered ? 'Covered' : c.error ? 'Not working' : c.used ? (c.asked ? `In use, ${c.asked[1]}p` : 'In use') : c.phase === 'live' ? 'Preview' : hush.cam.on ? 'Ready' : 'Off',
    board: playing ? `Playing ${playing.name}` : hush.live.sounds.length ? `${hush.live.sounds.length} ${hush.live.sounds.length === 1 ? 'sound' : 'sounds'}` : 'None yet',
    files: busy ? `${busy.state === 'loading' ? 'Opening' : 'Cleaning'}, ${Math.round(busy.progress * 100)}%` : hush.files.length ? `${hush.files.length} ready` : 'Clean a recording',
    settings: up.state === 'loading' ? `Updating, ${Math.round(up.progress * 100)}%` : up.version ? `Update to ${up.version}` : '',
  } as Record<string, string>);
  const wrong = $derived({ sound: !!st.error || hush.live.mute, camera: !!c.error || c.covered } as Record<string, boolean>);
  function key(e: KeyboardEvent) {
    const t = e.target as HTMLElement; const typing = t instanceof HTMLInputElement && t.type !== 'range';
    if (e.ctrlKey && e.key.toLowerCase() === 'z' && !typing) { e.preventDefault(); hush.undo(); }
    if (e.ctrlKey && !e.altKey && !e.shiftKey && /^[1-6]$/.test(e.key) && !typing) { e.preventDefault(); hush.page = pages[+e.key - 1][0]; }
  }
</script>
<svelte:window onkeydown={key} oncontextmenu={(e) => { if (!(e.target instanceof HTMLInputElement)) e.preventDefault(); }} />
{#if hush.failed}<main class="center"><h2>Hush could not start</h2><p class="soft">{hush.failed}</p></main>
{:else if hush.ready}
<main>
  <nav aria-label="Pages">
    <h1>Hush</h1>
    {#each pages as [id, name, icon], i (id)}<button class={{ last: id === 'settings' }} type="button" title="{name}, {state[id] ? `${state[id].toLowerCase()}, ` : ''}Ctrl + {i + 1}" aria-current={hush.page === id ? 'page' : undefined} onclick={() => (id === 'settings' && up.version ? hush.showUpdates() : (hush.page = id))}><span class="disc"><Icon name={icon} size={20} /></span><span class="name">{name}</span>{#if state[id]}<span class={['state', { wrong: wrong[id] }]}>{state[id]}</span>{/if}</button>{/each}
  </nav>
  <div class="page">
    {#if hush.page === 'live'}<LivePage />{:else if hush.page === 'sound'}<VoicePage />{:else if hush.page === 'camera'}<CameraPage />{:else if hush.page === 'files'}<FilePage />{:else if hush.page === 'board'}<Board />{:else}<Settings />{/if}
  </div>
  <Dock />
</main>
{#if hush.toast}<div class="toast deep" role="status"><span>{hush.toast.text}</span><button class="btn plain icon" type="button" aria-label="Dismiss" onclick={() => (hush.toast = null)}><Icon name="x" size={16} /></button></div>{/if}
{/if}
<style>
  main { height: 100%; display: grid; grid-template: minmax(0, 1fr) auto / 208px minmax(0, 1fr); overflow: hidden; } .center { place-content: center; justify-items: center; gap: 8px; grid-template: none; }
  nav { display: flex; flex-direction: column; gap: 4px; padding: 16px 8px 6px 12px; } h1 { padding: 0 8px 14px; font-size: 30px; font-weight: 800; letter-spacing: -0.035em; line-height: 1.1; }
  nav button { display: grid; grid-template-columns: 38px minmax(0, 1fr); align-items: center; gap: 0 11px; min-height: 54px; padding: 8px; border: 0; border-radius: 18px; background: none; color: var(--ink); font: inherit; text-align: left; transition: background 120ms; }
  .disc { grid-row: 1 / span 2; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 50%; background: var(--raised); transition: background 120ms, color 120ms; } nav button:hover { background: color-mix(in oklab, var(--raised) 60%, transparent); } nav button:hover .disc { background: var(--hover); }
  nav [aria-current], nav [aria-current]:hover { background: var(--panel); color: #fff; } nav [aria-current] .disc, nav [aria-current]:hover .disc { background: var(--one); color: var(--on-tint); } nav [aria-current] .state:not(.wrong) { color: oklch(0.85 0.045 262); }
  .name { font-weight: 640; line-height: 1.25; } .name:last-child { grid-row: 1 / span 2; } .state { overflow: hidden; color: var(--soft); font-size: 13px; line-height: 1.3; text-overflow: ellipsis; white-space: nowrap; } .wrong { justify-self: start; max-width: 100%; margin-top: 1px; padding: 0 7px; border-radius: 6px; background: var(--bad-fill); color: #fff; font-weight: 600; } .last { margin-top: auto; }
  .page { min-height: 0; min-width: 0; overflow: hidden; }
  .toast { position: fixed; left: 50%; bottom: 92px; z-index: 5; display: flex; align-items: center; gap: 8px; max-width: 560px; padding: 6px 6px 6px 18px; border-radius: 16px; box-shadow: 0 12px 28px -8px oklch(0.2 0.07 264 / 0.5); transform: translateX(-50%); animation: up 180ms var(--out); }
  @keyframes up { from { transform: translate(-50%, 8px); opacity: 0; } }
  @media (max-width: 1000px) { main { grid-template-columns: 68px minmax(0, 1fr); } nav { padding: 14px 4px 6px 10px; } h1 { padding: 0 0 10px; font-size: 20px; text-align: center; } nav button { justify-items: center; grid-template-columns: 1fr; padding: 0; } .name, .state { display: none; } }
</style>
