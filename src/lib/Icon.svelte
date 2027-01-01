<script lang="ts" module>
  const files = import.meta.glob(
    '/node_modules/@phosphor-icons/core/assets/{regular,bold}/{aperture,arrow-circle-up,arrow-counter-clockwise,arrow-left,arrow-line-up,arrow-right,arrows-in-line-vertical,arrows-left-right,arrows-out,arrows-vertical,broadcast,broom,camera,caret-down,caret-left-right,check,clock-counter-clockwise,equals,export,eyeglasses,fan,file-audio,film-strip,flip-horizontal,floppy-disk,folder-open,gauge,gear-six,headphones,house-line,keyboard,lamp,magic-wand,magnifying-glass,mask-happy,megaphone-simple,microphone,microphone-slash,music-notes,palette,pause,pencil-simple,play,plug,plus,power,radio,record,scissors,sliders-horizontal,smiley,speaker-high,squares-four,stop,sun,sun-dim,thermometer,trash,truck,user-focus,user-sound,video-camera,video-camera-slash,warning,wave-square,waveform,webcam,wind,x}{,-bold}.svg',
    { query: '?raw', import: 'default', eager: true },
  ) as Record<string, string>;
  const icons = Object.fromEntries(Object.entries(files).map(([k, v]) => [k.split('/').pop()!.replace('.svg', ''), v]));
</script>
<script lang="ts">
  let { name, size = 20, bold = false }: { name: string; size?: number; bold?: boolean } = $props();
</script>
<span class="icon" style="width:{size}px;height:{size}px" aria-hidden="true">{@html icons[bold ? `${name}-bold` : name] ?? ''}</span>
<style>
  .icon { display: inline-grid; flex: none; }
  .icon :global(svg) { width: 100%; height: 100%; fill: currentColor; }
</style>
