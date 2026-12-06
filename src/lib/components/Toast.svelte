<!--
  @component
  The stack of notifications at the top of the window, driven by `toastStore`. Each toast can be dismissed, and its menu lets the user change how much that kind of notification interrupts them or turn it off.
-->
<script lang="ts">
  import { fly, fade } from "../utils/motion";
  import {
    WarningIcon as AlertTriangle,
    XCircleIcon as XCircle,
    CheckCircleIcon as CheckCircle2,
    InfoIcon as Info,
    SparkleIcon as Sparkles,
    StarIcon as Star,
    FlagBannerFoldIcon as FlagBannerFold,
    ClipboardIcon as Clipboard,
    CheckIcon as Check,
    ArrowsClockwiseIcon as RefreshCw,
    ProhibitIcon,
    ExclamationMarkIcon,
    ArrowDownIcon,
    GearIcon,
  } from "phosphor-svelte";
  import X from "./XIcon.svelte";
  import {
    toastStore,
    followsPreferences,
    notificationTypeLabel,
    type NotificationType,
  } from "../stores/toast.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { portal } from "../utils/portal";
  import Button from "./Button.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import MoreIcon from "./MoreIcon.svelte";

  const MENU_WIDTH_PX = 288;
  // The toast stack is z-[100]; its menu has to open above it.
  const MENU_Z_CLASS = "z-[105]";

  // The type is captured on open, so an action still knows it after the menu (or its
  // toast) has gone away.
  let menu = $state<{ toastId: number; type: NotificationType; x: number; y: number } | null>(null);
  // Closes by itself if its toast goes away (auto-dismissed, or removed by a preference).
  let menuToast = $derived(
    menu ? toastStore.messages.find((m) => m.id === menu!.toastId) : undefined,
  );

  function openMenu(toastId: number, type: NotificationType, event: MouseEvent) {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    menu = {
      toastId,
      type,
      x: i18n.isRtl ? rect.left : rect.right - MENU_WIDTH_PX,
      y: rect.bottom + 4,
    };
  }

  function runMenuAction(action: (type: NotificationType) => void) {
    const type = menu!.type;
    menu = null;
    action(type);
  }

  const MILESTONE_ICONS = {
    flag: FlagBannerFold,
    star: Star,
    sparkle: Sparkles,
  } as const;

  const COPY_FEEDBACK_DURATION_MS = 1500;
  let copiedToastId = $state<number | null>(null);
  let copyTimeout: ReturnType<typeof setTimeout> | null = null;

  async function openExternalUrl(url: string) {
    try {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(url);
    } catch {
      window.open(url, "_blank");
    }
  }

  async function copyToClipboard(id: number, text: string) {
    try {
      if (navigator?.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      } else {
        const textArea = document.createElement("textarea");
        textArea.value = text;
        textArea.style.position = "fixed";
        textArea.style.left = "-999999px";
        textArea.style.top = "-999999px";
        document.body.appendChild(textArea);
        textArea.focus();
        textArea.select();
        document.execCommand("copy");
        textArea.remove();
      }
      if (copyTimeout) clearTimeout(copyTimeout);
      copiedToastId = id;
      copyTimeout = setTimeout(() => {
        if (copiedToastId === id) copiedToastId = null;
      }, COPY_FEEDBACK_DURATION_MS);
    } catch (err) {
      console.error("Failed to copy error to clipboard:", err);
    }
  }

  $effect(() => {
    return () => {
      if (copyTimeout) clearTimeout(copyTimeout);
    };
  });
</script>

<!-- Anchored inside the 80px (h-20) TopNavigation header, just before the w-16
     logo (sm and up, where the logo shows), and flush to the window edge below
     sm (where Immersive Mode force-engages and TopNavigation is hidden). The first
     grid row is at least the header's height with the first toast self-centered in
     it, so a short toast lines up vertically with the header controls, and a taller
     one grows the row downward instead of spilling above the window's top edge;
     any further toasts stack below in auto rows. The px-6 matches the header's
     own px-6 (and sm:end-22 = the w-16 logo + the header's gap-6), so the
     toast's end edge lines up with the search box's when they overlap. -->
<div
  use:portal
  class="fixed top-0 end-0 sm:end-22 z-[100] grid grid-rows-[minmax(5rem,auto)] justify-items-end gap-2 pointer-events-none px-6 [&>:first-child]:self-center"
>
  <!-- Nothing paints until saved notification preferences are applied (see loadPreferences). -->
  {#each toastStore.preferencesLoaded ? toastStore.messages : [] as toast (toast.id)}
    <div
      in:fly={{ x: i18n.isRtl ? -24 : 24, duration: 200 }}
      out:fade={{ duration: 150 }}
      class="pointer-events-auto flex items-start gap-2.5 px-4 py-2.5 rounded-lg border shadow-2xl text-sm font-semibold max-w-md
        {toast.variant === 'error'
        ? 'bg-brand-sidebar border-brand-text-primary text-brand-text-primary anim-warn-shake'
        : toast.variant === 'warning'
          ? 'bg-brand-sidebar border-brand-text-primary/50 text-brand-text-primary anim-warn-shake'
          : toast.variant === 'milestone'
            ? 'bg-brand-gold-surface border-brand-gold/50 text-brand-gold'
            : 'bg-brand-sidebar border-brand-border text-brand-text-primary'}"
    >
      {#if toast.task}
        <div
          class="relative w-4 h-4 shrink-0 flex items-center justify-center translate-y-[calc((1lh-1rem)/2)]"
        >
          {#if toast.task.status === "running"}
            {#if typeof toast.task.progress === "number"}
              <svg class="w-4 h-4 -rotate-90 origin-center shrink-0" viewBox="0 0 20 20">
                <circle
                  cx="10"
                  cy="10"
                  r="7.5"
                  class="stroke-brand-border/40 fill-none"
                  stroke-width="2.5"
                />
                <circle
                  cx="10"
                  cy="10"
                  r="7.5"
                  class="stroke-brand-accent-text fill-none transition-all duration-300 ease-out"
                  stroke-width="2.5"
                  stroke-linecap="round"
                  stroke-dasharray="47.12"
                  stroke-dashoffset={47.12 * (1 - Math.min(1, Math.max(0, toast.task.progress)))}
                />
              </svg>
            {:else}
              <svg
                class="w-4 h-4 animate-spin text-brand-accent-text shrink-0"
                viewBox="0 0 20 20"
                fill="none"
              >
                <circle
                  cx="10"
                  cy="10"
                  r="7.5"
                  stroke="currentColor"
                  stroke-width="2.5"
                  stroke-dasharray="24 24"
                  stroke-linecap="round"
                  class="opacity-75"
                />
              </svg>
            {/if}
          {:else if toast.task.status === "done"}
            <span class="relative inline-flex w-4 h-4 shrink-0 items-center justify-center">
              <span class="absolute inset-0 rounded-full anim-glow-ring"></span>
              <CheckCircle2 class="w-4 h-4 text-brand-accent-text anim-check-pop" />
            </span>
          {:else if toast.task.status === "failed"}
            <AlertTriangle class="w-4 h-4 shrink-0 text-brand-text-secondary" />
          {/if}
        </div>
      {:else if toast.variant === "error"}
        <XCircle class="w-4 h-4 shrink-0 translate-y-[calc((1lh-1rem)/2)]" />
      {:else if toast.variant === "warning"}
        <AlertTriangle class="w-4 h-4 shrink-0 translate-y-[calc((1lh-1rem)/2)]" />
      {:else if toast.variant === "success"}
        <span
          class="relative inline-flex w-4 h-4 shrink-0 items-center justify-center translate-y-[calc((1lh-1rem)/2)]"
        >
          <span class="absolute inset-0 rounded-full anim-glow-ring"></span>
          <CheckCircle2 class="w-4 h-4 text-brand-accent-text anim-check-pop" />
        </span>
      {:else if toast.variant === "milestone"}
        {@const milestoneIcon = toast.milestoneIcon ?? "sparkle"}
        {@const MilestoneIcon = MILESTONE_ICONS[milestoneIcon]}
        <span
          class="relative inline-flex w-5 h-5 shrink-0 items-center justify-center translate-y-[calc((1lh-1.25rem)/2)]"
        >
          <span class="absolute inset-0 rounded-full anim-gold-ring"></span>
          <MilestoneIcon
            class="w-5 h-5 text-brand-gold anim-milestone-bounce"
            data-milestone-icon={milestoneIcon}
          />
        </span>
      {:else}
        <Info class="w-4 h-4 shrink-0 text-brand-accent-text translate-y-[calc((1lh-1rem)/2)]" />
      {/if}
      {#if toast.task}
        <div class="flex-1 min-w-0 flex flex-col justify-center">
          <div class="flex items-center justify-between gap-3">
            <span
              class="text-pretty transition-all duration-200"
              class:text-brand-text-secondary={toast.task.status === "done"}
            >
              {toast.task.status === "done"
                ? toast.task.completedText || toast.task.taskName || toast.text
                : toast.text}
            </span>
            {#if toast.task.status === "running" && toast.task.current !== undefined && toast.task.total !== undefined}
              <span class="text-xs font-mono text-brand-text-secondary shrink-0 select-none">
                {toast.task.current} / {toast.task.total}
              </span>
            {/if}
          </div>
          {#if toast.task.status === "running" && typeof toast.task.progress === "number"}
            <div
              class="w-full bg-brand-main rounded-full h-1 overflow-hidden border border-brand-border/40 mt-1.5"
            >
              <div
                class="bg-brand-accent h-1 rounded-full transition-all duration-300 ease-out"
                style="width: {Math.min(100, Math.max(0, toast.task.progress * 100))}%"
              ></div>
            </div>
          {/if}
        </div>
      {:else if toast.url}
        <button
          type="button"
          onclick={() => openExternalUrl(toast.url!)}
          class="flex-1 min-w-0 wrap-anywhere text-start underline decoration-dotted underline-offset-2 hover:decoration-solid text-pretty"
        >
          {toast.text}
        </button>
      {:else if toast.moreCount}
        <span class="flex-1 min-w-0 flex flex-col">
          <span class="wrap-anywhere text-pretty">{toast.text}</span>
          <span class="text-xs text-brand-text-secondary" data-toast-more>
            {i18n.plural("notifications.moreCount", toast.moreCount)}
          </span>
        </span>
      {:else}
        <span class="flex-1 min-w-0 wrap-anywhere text-pretty">{toast.text}</span>
      {/if}
      <div class="flex items-center gap-1 shrink-0 self-center">
        {#if toast.action}
          <Button
            onclick={() => toast.action!.onClick()}
            variant="primary"
            size="sm"
            class="shrink-0 -my-1.5"
          >
            {#if toast.action.icon === "refresh"}
              <RefreshCw class="w-3.5 h-3.5" />
            {/if}
            {toast.action.label}
          </Button>
        {/if}
        {#if toast.variant === "error"}
          <button
            type="button"
            onclick={() => copyToClipboard(toast.id, toast.text)}
            class="opacity-60 hover:opacity-100 transition-opacity p-0.5 rounded cursor-pointer"
            title={copiedToastId === toast.id
              ? i18n.t("toast.copied", {}, "Copied to clipboard")
              : i18n.t("toast.copyError", {}, "Copy error to clipboard")}
            aria-label={copiedToastId === toast.id
              ? i18n.t("toast.copied", {}, "Copied to clipboard")
              : i18n.t("toast.copyError", {}, "Copy error to clipboard")}
          >
            {#if copiedToastId === toast.id}
              <Check class="w-3.5 h-3.5 text-brand-accent-text" />
            {:else}
              <Clipboard class="w-3.5 h-3.5" />
            {/if}
          </button>
        {/if}
        {#if followsPreferences(toast)}
          <button
            type="button"
            onclick={(e) => openMenu(toast.id, toast.type, e)}
            class="opacity-60 hover:opacity-100 transition-opacity p-0.5 rounded cursor-pointer"
            title={i18n.t("notifications.options")}
            aria-label={i18n.t("notifications.options")}
            aria-haspopup="menu"
            aria-expanded={menu?.toastId === toast.id}
          >
            <MoreIcon class="w-3.5 h-3.5" />
          </button>
        {/if}
        <button
          type="button"
          onclick={() => {
            if (copiedToastId === toast.id) {
              if (copyTimeout) clearTimeout(copyTimeout);
              copiedToastId = null;
            }
            toastStore.dismiss(toast.id);
          }}
          class="opacity-60 hover:opacity-100 transition-opacity p-0.5 rounded cursor-pointer"
          title={i18n.t("toast.dismiss", {}, "Dismiss notification")}
          aria-label={i18n.t("toast.dismiss", {}, "Dismiss notification")}
        >
          <X class="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  {/each}
</div>

{#if menu && menuToast}
  {@const typeName = notificationTypeLabel(menu.type)}
  <ContextMenu
    x={menu.x}
    y={menu.y}
    onClose={() => (menu = null)}
    widthPx={MENU_WIDTH_PX}
    zClass={MENU_Z_CLASS}
  >
    <ContextMenuItem
      icon={ProhibitIcon}
      label={i18n.t("notifications.turnOffType", { type: typeName })}
      onclick={() => runMenuAction((type) => toastStore.turnOff(type))}
    />
    {#if menuToast.autoDismisses}
      <ContextMenuItem
        icon={ExclamationMarkIcon}
        label={i18n.t("notifications.makeHighPriority", { type: typeName })}
        onclick={() => runMenuAction((type) => toastStore.setPreference(type, "high"))}
      />
    {:else}
      <ContextMenuItem
        icon={ArrowDownIcon}
        label={i18n.t("notifications.makeLowPriority", { type: typeName })}
        onclick={() => runMenuAction((type) => toastStore.setPreference(type, "low"))}
      />
    {/if}
    <ContextMenuDivider />
    <ContextMenuItem
      icon={GearIcon}
      label={i18n.t("notifications.openSettings")}
      onclick={() => runMenuAction(() => navigationStore.openSettings("general"))}
    />
  </ContextMenu>
{/if}
