<script lang="ts" module>
  const files = import.meta.glob(
    '/node_modules/@phosphor-icons/core/assets/regular/{waveform,pause,user-sound,truck,arrows-vertical,megaphone-simple,arrows-in-line-vertical,arrow-line-up,sun-dim,microphone,microphone-slash,headphones,speaker-high,magnifying-glass,x,arrow-counter-clockwise,floppy-disk,trash,record,stop,play,export,warning,check,fan,house-line,plug,wind,wave-square,equals,magic-wand,scissors,sliders-horizontal,mask-happy,music-notes,radio,plus,folder-open,arrow-circle-up,clock-counter-clockwise,broom,eyeglasses,sun,thermometer,film-strip,arrows-out,aperture,lamp,smiley,palette,camera,user-focus,video-camera,video-camera-slash,webcam,flip-horizontal,arrows-left-right,gauge,caret-left-right}.svg',
    { query: '?raw', import: 'default', eager: true },
  ) as Record<string, string>;
  const icons = Object.fromEntries(Object.entries(files).map(([k, v]) => [k.split('/').pop()!.replace('.svg', ''), v]));
</script>
<script lang="ts">
  let { name, size = 20 }: { name: string; size?: number } = $props();
</script>
<span class="icon" style="width:{size}px;height:{size}px" aria-hidden="true">{@html icons[name] ?? ''}</span>
<style>
  .icon { display: inline-grid; flex: none; }
  .icon :global(svg) { width: 100%; height: 100%; fill: currentColor; }
</style>
