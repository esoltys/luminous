<!--
  @component
  Cross-platform creator music and merch cards shown in Supporting Luminous on both
  Windows and Linux: static bundled artwork with external links (no iframes or
  unsolicited network requests).
-->
<script lang="ts">
  import { ArrowSquareOutIcon as External } from "phosphor-svelte";
  import { siBandcamp, siRedbubble, type SimpleIcon } from "simple-icons";
  import { i18n } from "../stores/i18n.svelte";
  import { SUPPORT_EXTRAS, type SupportExtraPlatform } from "../support/catalog";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import Button from "./Button.svelte";

  const BRAND_ICONS: Record<SupportExtraPlatform, SimpleIcon> = {
    bandcamp: siBandcamp,
    redbubble: siRedbubble,
  };
</script>

<section aria-labelledby="support-extras-heading" class="space-y-3">
  <h2 id="support-extras-heading" class="label-heading text-brand-text-secondary">
    {i18n.t("support.extrasHeading")}
  </h2>
  <div class="grid grid-cols-1 @xl:grid-cols-2 items-stretch gap-4">
    {#each SUPPORT_EXTRAS as item (item.id)}
      <article
        class="bg-brand-sidebar border border-brand-border rounded-2xl p-4 flex flex-col gap-3"
        data-support-extra={item.id}
      >
        <div class="flex items-center gap-2">
          <svg
            width="16"
            height="16"
            viewBox="0 0 24 24"
            fill="currentColor"
            class="w-4 h-4 shrink-0 text-brand-accent-text"
            aria-hidden="true"
          >
            <path d={BRAND_ICONS[item.platform].path} />
          </svg>
          <span
            class="label-small px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text"
          >
            {i18n.t(item.categoryKey)}
          </span>
        </div>

        <div class="flex items-start gap-3.5 flex-1">
          <div
            class="w-24 h-24 shrink-0 rounded-xl overflow-hidden border border-brand-border {item.lightBackdrop
              ? 'bg-white p-1'
              : 'bg-brand-main'}"
          >
            <img
              src={item.art}
              alt=""
              width="96"
              height="96"
              class="w-full h-full {item.lightBackdrop ? 'object-contain' : 'object-cover'}"
            />
          </div>
          <div class="min-w-0 flex-1 space-y-1">
            <h3 class="text-sm font-bold text-brand-text-primary">
              {item.title}
            </h3>
            <p class="text-xs text-brand-text-secondary leading-relaxed">
              {i18n.t(item.descriptionKey)}
            </p>
          </div>
        </div>

        <Button
          variant="secondary"
          size="sm"
          onclick={() => void openExternalUrl(item.url)}
          class="w-full mt-auto"
        >
          <span>{i18n.t(item.actionKey)}</span>
          <External class="w-3.5 h-3.5" />
        </Button>
      </article>
    {/each}
  </div>
</section>
