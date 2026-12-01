<script lang="ts" generics="T extends string">
  type Option = { value: T; label: string }
  let { legend, name, options, value = $bindable(), width }: { legend: string; name: string; options: Option[]; value: T; width?: string } = $props()
</script>

<fieldset class="seg" style:width>
  <legend>{legend}</legend>
  {#each options as o (o.value)}
    <label><input type="radio" {name} value={o.value} bind:group={value} />{o.label}</label>
  {/each}
</fieldset>
