<!--
  @component
  The detail dialog behind a `SettingsOverviewCard`: a `Modal` whose header shows the service's
  logo tile (32px) and status text as the subtitle, so card and modal never drift apart. There is
  no footer; settings apply at once, and the header close button or Escape is the only way out.
  Group the body with `SettingsDetailSection`. Use `size="xl"` for source lists.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import Modal from "./Modal.svelte";
  import type { SettingsCardStatus } from "./settingsCards";

  interface Props {
    title: string;
    /** Short tag beside the title, matching the overview card's badge. */
    badge?: string;
    status: SettingsCardStatus;
    /** Renders only the logo or glyph; the modal draws the 32px tile. */
    icon: Snippet;
    size?: "lg" | "xl";
    headerActions?: Snippet;
    onClose: () => void;
    children: Snippet;
  }

  let {
    title,
    badge,
    status,
    icon: logo,
    size = "lg",
    headerActions,
    onClose,
    children,
  }: Props = $props();
</script>

<Modal {onClose} {size} {title} titleBadge={badge} subtitle={status.text} {headerActions}>
  {#snippet icon()}
    <div
      class="w-8 h-8 shrink-0 rounded-lg bg-brand-sidebar flex items-center justify-center overflow-hidden"
    >
      {@render logo()}
    </div>
  {/snippet}
  <div class="p-6 flex flex-col gap-5 overflow-y-auto min-h-0 flex-1">
    {@render children()}
  </div>
</Modal>
