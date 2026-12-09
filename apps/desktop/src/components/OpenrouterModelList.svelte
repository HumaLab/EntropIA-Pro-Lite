<script lang="ts">
  import ModelPicker from './ModelPicker.svelte'

  /**
   * Backward-compatible wrapper kept while callers migrate: the shared
   * `ModelPicker` (S5) owns the behavior now. New fields use `ModelPicker`
   * directly with the route from `lib/model-fields`.
   */
  let {
    selected = '',
    onchoose,
    label,
    emptyLabel,
  }: {
    selected?: string
    onchoose: (id: string) => void
    /** Field label, shown above the input. */
    label: string
    /** The "no model of its own" option (the general model applies). */
    emptyLabel: string
  } = $props()
</script>

<ModelPicker route="openrouter" value={selected} {onchoose} {label} allowEmpty {emptyLabel} />
