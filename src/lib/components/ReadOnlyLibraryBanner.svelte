<script lang="ts">
  import { LockSimpleIcon as Lock } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { collectionStore } from "../stores/collection.svelte";
</script>

<!-- A newer build changed how this library is stored, so this one opens it
     read-only: the backend refuses every write (`DbAccess::ReadOnly`), and this
     strip tells the user why edits fail and what fixes it. -->
{#if collectionStore.dbSchemaStatus?.db_access === "read_only"}
  <div
    role="status"
    class="flex items-center gap-2 px-3 py-1.5 bg-brand-accent/15 border-b border-brand-accent/30 text-xs text-brand-text-secondary select-none"
  >
    <Lock class="w-4 h-4 shrink-0 text-brand-accent-text" />
    <span class="text-pretty">{i18n.t("dbReadOnly.text")}</span>
  </div>
{/if}
