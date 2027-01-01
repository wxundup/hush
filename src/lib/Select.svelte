<script lang="ts">
  type O = { value: string; label: string; hint?: string; disabled?: boolean };
  let { value, options, label, icon, change }: { value: string; options: O[]; label: string; icon?: import('svelte').Snippet; change: (v: string) => void } = $props();
</script>
<label class="select">{@render icon?.()}
  <select aria-label={label} {value} onchange={(e) => { const v = e.currentTarget.value; e.currentTarget.value = value; change(v); }}>
    <button type="button"><selectedcontent></selectedcontent></button>
    {#each options as o (o.value)}<option value={o.value} disabled={o.disabled}>{o.label}{o.hint ? `, ${o.hint}` : ''}</option>{/each}
  </select>
</label>
<style>
  .select { display: inline-flex; align-items: center; gap: 8px; min-width: 0; color: var(--soft); }
  select { appearance: base-select; display: flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 0; max-width: 100%; height: 36px; padding: 0 10px 0 12px; border: 1px solid transparent; border-radius: 7px; background: var(--raised); color: var(--ink); font: inherit; font-weight: 530; text-overflow: ellipsis; white-space: nowrap; overflow: hidden; cursor: pointer; transition: background 120ms; }
  select > button { display: contents; }
  selectedcontent { flex: 1; min-width: 0; overflow: hidden; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
  select:hover { background: var(--hover); }
  select::picker(select) { appearance: base-select; margin: 4px 0; padding: 4px; border: 1px solid var(--track); border-radius: 9px; background: var(--raised); color: var(--ink); box-shadow: 0 12px 28px -8px rgb(0 0 0 / 0.5); max-height: 340px; }
  select::picker-icon { color: var(--soft); font-size: 9px; }
  option { min-height: 34px; padding: 0 12px 0 8px; border-radius: 6px; font-weight: 480; }
  option:hover, option:focus { background: var(--hover); outline: none; }
  option:disabled { color: var(--faint); }
</style>
