<!--
  @component
  A dialog over a dimmed backdrop, portaled to the end of the page. Pass `title` (with optional `subtitle`, `icon` and `headerActions`) for the standard header with its close button; without a title the modal is body-only and `ariaLabelledby` can point at your own heading.
  Escape and every `onKeydown` go to the top-most open Modal only, so a ConfirmDialog over an editor closes alone. A backdrop click (when `closeOnBackdropClick`) calls `onClose` too. Focus moves into the dialog on open and returns to the opener on close.
-->
<script lang="ts" module>
  /** Open modals, bottom to top. Only the last one reacts to the keyboard. */
  const openModals: symbol[] = [];
</script>

<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { portal } from "../utils/portal";
  import { i18n } from "../stores/i18n.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import X from "./XIcon.svelte";

  interface Props {
    onClose: () => void;
    onKeydown?: (e: KeyboardEvent) => void;
    maxWidth?: string;
    class?: string;
    closeOnBackdropClick?: boolean;
    /** Renders the standard header and labels the dialog with it. */
    title?: string;
    subtitle?: string;
    /** Leading header icon, e.g. `<Sliders class="w-4 h-4 text-brand-accent-text" />`. */
    icon?: Snippet;
    /** Extra header controls, placed before the close button. */
    headerActions?: Snippet;
    /** Disables the header's close button (Escape and the backdrop still call `onClose`). */
    closeDisabled?: boolean;
    /** Labels the dialog when there is no `title` and the body has its own heading. */
    ariaLabelledby?: string;
    children: Snippet;
  }

  let {
    onClose,
    onKeydown,
    maxWidth = "max-w-lg",
    class: className = "",
    closeOnBackdropClick = false,
    title,
    subtitle,
    icon,
    headerActions,
    closeDisabled = false,
    ariaLabelledby,
    children,
  }: Props = $props();

  const id = Symbol("modal");
  const uid = $props.id();
  const titleId = `${uid}-title`;
  let dialogEl: HTMLDivElement | undefined = $state();

  onMount(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    openModals.push(id);
    // A child that took focus itself (an autofocused input) keeps it.
    if (dialogEl && !dialogEl.contains(document.activeElement)) dialogEl.focus();
    return () => {
      openModals.splice(openModals.indexOf(id), 1);
      if (opener?.isConnected) opener.focus();
    };
  });

  function handleKeydown(e: KeyboardEvent) {
    if (openModals[openModals.length - 1] !== id) return;
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
    onKeydown?.(e);
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  use:portal
  role="presentation"
  class="fixed inset-0 z-50 flex items-center justify-center p-4 modal-scrim select-none"
  onclick={closeOnBackdropClick
    ? (e) => {
        if (e.target === e.currentTarget) onClose();
      }
    : undefined}
>
  <div
    bind:this={dialogEl}
    role="dialog"
    aria-modal="true"
    aria-labelledby={title ? titleId : ariaLabelledby}
    tabindex="-1"
    class="bg-brand-sidebar border border-brand-border rounded-2xl w-full {maxWidth} overflow-hidden shadow-2xl flex flex-col text-brand-text-primary outline-none {className}"
  >
    {#if title}
      <div
        class="min-h-14 flex items-center gap-3 px-6 py-2 border-b border-brand-border shrink-0 bg-brand-main"
      >
        {#if icon}{@render icon()}{/if}
        <div class="flex-1 min-w-0">
          <h2 id={titleId} class="text-sm font-bold text-balance text-brand-text-primary">
            {title}
          </h2>
          {#if subtitle}
            <p class="text-xs text-brand-text-secondary truncate">{subtitle}</p>
          {/if}
        </div>
        {#if headerActions}{@render headerActions()}{/if}
        <IconActionButton
          variant="ghost"
          size="md"
          title={i18n.t("common.close")}
          onclick={onClose}
          disabled={closeDisabled}
        >
          {#snippet icon()}<X class="w-4 h-4" />{/snippet}
        </IconActionButton>
      </div>
    {/if}
    {@render children()}
  </div>
</div>
