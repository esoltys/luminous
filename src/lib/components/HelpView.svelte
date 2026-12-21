<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { walkthroughStore } from "../stores/walkthrough.svelte";
  import {
    CompassIcon as Compass,
    BugIcon as Bug,
    LifebuoyIcon as Lifebuoy,
  } from "phosphor-svelte";
  import { GET_HELP_URL, REPORT_BUG_URL } from "../utils/supportLinks";
  import LoadingSpinner from "./LoadingSpinner.svelte";
  import Button from "./Button.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";

  import { navigationStore } from "../stores/navigation.svelte";

  /**
   * Shown as icon-only buttons in narrow windows, so the name lives in the
   * tooltip and accessible label rather than only in the visible text.
   */
  const supportLinks = [
    { key: "help.getHelp", fallback: "Get help", url: GET_HELP_URL, icon: Lifebuoy },
    { key: "help.reportBug", fallback: "Report a bug", url: REPORT_BUG_URL, icon: Bug },
  ] as const;

  let isLoading = $state(true);
  let frameElement = $state<HTMLIFrameElement | null>(null);

  let targetSection = $derived(navigationStore.helpSection);
  let iframeSrc = $derived(
    targetSection
      ? `/luminous-user-guide-${i18n.manualLanguage}.html#${targetSection}`
      : `/luminous-user-guide-${i18n.manualLanguage}.html`,
  );

  $effect(() => {
    if (!isLoading && targetSection && frameElement?.contentWindow) {
      try {
        const href = frameElement.contentWindow.location.href;
        if (href && !href.startsWith("about:")) {
          const frameHash = frameElement.contentWindow.location.hash.slice(1);
          if (frameHash !== targetSection) {
            frameElement.contentWindow.location.hash = targetSection;
          }
        }
      } catch {
        // Cross-origin fallback (should not occur since it is bundled locally)
      }
    }
  });

  /**
   * Open the guide's web links in the system browser. Inside the iframe a
   * link would otherwise navigate the guide away, or — with target=_blank —
   * ask for a new webview window, which the app doesn't allow, so nothing
   * happens. In-page anchors and the guide's own files are left alone.
   */
  function openWebLinksExternally(doc: Document) {
    doc.addEventListener("click", (e) => {
      const link = (e.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!link || !/^https?:$/.test(link.protocol) || link.origin === doc.location.origin) return;
      e.preventDefault();
      openExternalUrl(link.href);
    });
  }
</script>

<div class="@container relative flex flex-col h-full overflow-hidden bg-brand-main">
  {#if isLoading}
    <div
      class="absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-brand-main"
    >
      <LoadingSpinner label={i18n.t("help.loading", {}, "Loading user guide...")} />
    </div>
  {/if}
  <div class="absolute top-4 end-6 z-20 flex flex-wrap justify-end gap-2">
    {#each supportLinks as link (link.key)}
      {const label = $derived(i18n.t(link.key, {}, link.fallback))}
      <Button
        onclick={() => openExternalUrl(link.url)}
        variant="secondary"
        size="sm"
        title={label}
        aria-label={label}
      >
        <link.icon class="w-3.5 h-3.5" />
        <span class="hidden @3xl:inline">{label}</span>
      </Button>
    {/each}
    <Button onclick={() => walkthroughStore.start()} variant="secondary" size="sm">
      <Compass class="w-3.5 h-3.5" />
      {i18n.t("walkthrough.restartTour", {}, "Restart feature walkthrough")}
    </Button>
  </div>
  <iframe
    bind:this={frameElement}
    src={iframeSrc}
    title={i18n.t("sidebar.help")}
    class="flex-1 w-full h-full border-0 transition-opacity duration-150 {isLoading
      ? 'opacity-0'
      : 'opacity-100'}"
    onload={(e) => {
      const frame = e.currentTarget as HTMLIFrameElement;
      try {
        const href = frame.contentWindow?.location.href;
        if (!href || href.startsWith("about:")) {
          return;
        }
      } catch {
        // Ignore cross-origin checks
      }
      isLoading = false;
      if (!targetSection) {
        frame.contentWindow?.scrollTo(0, 0);
      }
      if (frame.contentDocument) openWebLinksExternally(frame.contentDocument);
    }}
  ></iframe>
</div>
