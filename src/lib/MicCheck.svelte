<script lang="ts">
  import Choice from './Choice.svelte'; import Icon from './Icon.svelte'; import { byId } from './schema'; import { hush } from './state.svelte';
  const c = $derived(hush.check); const f = $derived(hush.frame);
</script>
<div aria-live="polite">
{#if c.phase === 'idle'}
  <h2>Set everything up for this mic</h2>
  <p>Hush listens to your room for a moment, then to your voice, and picks every setting to match. It takes about 15 seconds.</p>
  <p>Sit where you normally sit, with your fan or PC running as usual.</p>
  <button class="btn main" type="button" disabled={!hush.live.status.running} onclick={() => hush.startCheck()}>Tune to my mic</button> <button class="btn plain" type="button" onclick={() => hush.setPrefs({ welcomed: true })}>Not now</button>
{:else if c.phase === 'quiet' || c.phase === 'talk'}
  <h2>{c.phase === 'quiet' ? 'Stay quiet for a moment' : 'Now talk like you normally do'}</h2>
  <div class="bar" role="progressbar" aria-label={c.phase === 'quiet' ? 'Listening to the room' : 'Listening to your voice'} aria-valuenow={Math.round(c.progress * 100)}><i class={{ room: c.phase === 'quiet' }} style="transform:scaleX({c.progress})"></i></div>
  {#if c.phase === 'quiet'}<p>Hush is measuring your room.</p>
  {:else}<p class="read">“She sells fresh fish by the quiet harbor. Six boats came back before breakfast, packed with ice, and Peter bought the biggest pike of them all.”</p><p>{c.heard ? 'Hearing you. Read this out loud, or say anything you like.' : 'Read this out loud, or say anything you like. The bar only moves while you speak.'}</p>{/if}
  <button class="btn" type="button" onclick={() => hush.cancelCheck()}>Cancel</button>
{:else if c.phase === 'working'}
  <h2>Working out your settings</h2><div class="bar" role="progressbar" aria-label="Working"><i class="wait"></i></div>
{:else if c.phase === 'failed'}
  <h2>That did not work</h2><p>{c.why}</p><button class="btn main" type="button" onclick={() => hush.startCheck()}>Try again</button>
{:else}
  <h2>Hush is tuned to your mic</h2>
  <ul>{#each c.report.notes as n (n.id + n.text)}<li class={{ bad: n.level === 2, good: n.level === 0 }}><Icon name={n.level === 0 ? 'check' : 'warning'} size={18} />
    {#if byId[n.id]}<button type="button" onclick={() => hush.open(n.id)}>{n.text}</button>{:else}<span>{n.text}</span>{/if}</li>{/each}</ul>
  <h3>Hear the difference</h3>
  <div class="hear"><button class="btn" type="button" onclick={() => hush.listen(f?.listen === 'take' ? 'off' : 'take')}><Icon name={f?.listen === 'take' ? 'stop' : 'play'} size={18} />{f?.listen === 'take' ? 'Stop' : 'Play what you said'}</button>
    <Choice label="What you hear" value={f?.original ? 'original' : 'clean'} options={[{ value: 'original', label: 'Original' }, { value: 'clean', label: 'Clean' }]} change={(v) => hush.original(v === 'original')} /></div>
  <div class="hear"><button class="btn plain" type="button" onclick={() => hush.startCheck()}>Run it again</button><button class="btn plain" type="button" disabled={!hush.canUndo} onclick={() => { hush.undo(); hush.cancelCheck(); }}>Go back to my old settings</button><button class="btn main" type="button" onclick={() => hush.cancelCheck()}>Done</button></div>
{/if}
</div>
<style>
  h2 { margin-bottom: 8px; } .btn + .btn { margin-left: 4px; } .hear .btn + .btn { margin-left: 0; } p { margin-bottom: 12px; color: var(--soft); text-wrap: pretty; } .read { color: var(--ink); font-size: 16px; line-height: 1.5; }
  .bar { height: 6px; margin: 16px 0; border-radius: 4px; background: var(--well); overflow: hidden; } .bar i { display: block; height: 100%; border-radius: 4px; background: var(--ink); transform-origin: left; transition: transform 100ms linear; } .bar .room { background: var(--ink); }
  .bar .wait { width: 35%; animation: go 1.1s ease-in-out infinite alternate; } @keyframes go { to { transform: translateX(186%); } }
  ul { display: grid; gap: 10px; margin: 12px 0 20px; padding: 0; list-style: none; } li { display: flex; gap: 10px; } li :global(.icon) { margin-top: 1px; color: var(--ink); } .good :global(.icon) { color: var(--soft); } .bad :global(.icon) { color: var(--bad); }
  li button { padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; } li button:hover { text-decoration: underline; text-underline-offset: 3px; }
  .hear { display: flex; flex-wrap: wrap; gap: 8px; margin: 8px 0 12px; }
</style>
