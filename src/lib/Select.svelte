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
  select { appearance: base-select; display: flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 0; max-width: 100%; height: 36px; padding: 0 10px 0 12px; border: 1px solid var(--line); border-radius: 8px; background: var(--panel); color: var(--ink); font: inherit; font-weight: 550; text-overflow: ellipsis; white-space: nowrap; overflow: hidden; cursor: pointer; }
  select > button { display: contents; }
  selectedcontent { flex: 1; min-width: 0; overflow: hidden; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
  select:hover { border-color: var(--faint); }
  select::picker(select) { appearance: base-select; margin: 6px 0; padding: 6px; border: 1px solid var(--line); border-radius: 10px; background: var(--raised); color: var(--ink); box-shadow: 0 12px 32px -8px rgb(0 0 0 / 0.45); max-height: 340px; }
  select::picker-icon { color: var(--faint); font-size: 10px; }
  option { min-height: 34px; padding: 0 12px 0 8px; border-radius: 6px; font-weight: 500; }
  option:hover, option:focus { background: var(--hover); outline: none; }
  option::checkmark { color: var(--voice); }
  option:disabled { color: var(--faint); }
</style>
