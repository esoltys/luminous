<script lang="ts">
  import { WarningIcon as AlertTriangle } from "phosphor-svelte";
  import X from "./XIcon.svelte";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import { i18n } from "../stores/i18n.svelte";

  let {
    title,
    message,
    confirmLabel,
    cancelLabel,
    danger = true,
    onConfirm,
    onCancel,
  }: {
    title: string;
    /** Explanatory message. Newlines (`\n`) are preserved via `whitespace-pre-line` to format lists and bullet points. */
    message: string;
    confirmLabel: string;
    cancelLabel: string;
    /** Marks a destructive or risky choice with a warning icon. False for a
     * plain yes/no, such as offering an import. */
    danger?: boolean;
    onConfirm: () => void;
    onCancel: () => void;
  } = $props();

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Enter") {
      const target = e.target as HTMLElement;
      if (target.tagName === "BUTTON") return;
      e.preventDefault();
      onConfirm();
    }
  }
</script>

<Modal onClose={onCancel} onKeydown={handleKeydown} maxWidth="max-w-sm">
  <div
    class="h-14 flex items-center justify-between px-6 border-b border-brand-border shrink-0 bg-brand-main"
  >
    <div class="flex items-center gap-2">
      {#if danger}
        <AlertTriangle class="w-4 h-4 text-brand-accent-text" data-testid="confirm-danger-icon" />
      {/if}
      <h3 class="text-sm font-bold text-balance text-brand-text-primary">{title}</h3>
    </div>
    <button
      onclick={onCancel}
      aria-label={i18n.t("common.close")}
      title={i18n.t("common.close")}
      class="text-brand-text-secondary hover:text-brand-text-primary transition-colors"
    >
      <X class="w-4 h-4" />
    </button>
  </div>

  <div class="p-6">
    <p class="text-sm text-brand-text-secondary text-pretty whitespace-pre-line">{message}</p>
  </div>

  <div
    class="flex items-center justify-end gap-3 px-6 py-4 border-t border-brand-border bg-brand-main"
  >
    <Button onclick={onCancel} variant="secondary" size="sm">
      {cancelLabel}
    </Button>
    <Button onclick={onConfirm} variant="primary" size="sm">
      {confirmLabel}
    </Button>
  </div>
</Modal>
