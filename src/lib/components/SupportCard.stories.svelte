<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { i18n } from "../stores/i18n.svelte";
  import { updaterStore } from "../stores/updater.svelte";
  import SupportCard from "./SupportCard.svelte";

  // Which install the card thinks it is running in decides whether the Store add-ons sentence shows.
  function installFormat(format: string) {
    return () => {
      const previous = {
        detected: updaterStore.installFormatDetected,
        info: updaterStore.installFormat,
      };
      updaterStore.installFormatDetected = true;
      updaterStore.installFormat = { format, human_name: "", supports_self_update: false };
      return () => {
        updaterStore.installFormatDetected = previous.detected;
        updaterStore.installFormat = previous.info;
      };
    };
  }

  // Shows the card in another language, putting the previous one back afterwards.
  function inLocale(locale: Parameters<typeof i18n.setLocale>[0]) {
    return async () => {
      const previous = i18n.currentLocale;
      await i18n.setLocale(locale);
      return () => i18n.setLocale(previous);
    };
  }

  const { Story } = defineMeta({
    title: "Cards/SupportCard",
    component: SupportCard,
    render: template,
    beforeEach: installFormat("windows_setup"),
  });
</script>

{#snippet template()}
  <div class="w-full max-w-[44rem]">
    <SupportCard />
  </div>
{/snippet}

<Story name="Default" />
<Story
  name="Store build"
  beforeEach={installFormat("msix")}
  parameters={{ docs: { story: { inline: false, height: "220px" } } }}
/>
<Story
  name="French (Canada)"
  beforeEach={inLocale("fr-CA")}
  parameters={{ docs: { story: { inline: false, height: "220px" } } }}
/>
<Story name="Narrow">
  {#snippet template()}
    <div class="w-[20rem]">
      <SupportCard />
    </div>
  {/snippet}
</Story>
