<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { updaterStore } from "../stores/updater.svelte";
  import SettingsSupportCard from "./SettingsSupportCard.svelte";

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

  const { Story } = defineMeta({
    title: "Settings/SettingsSupportCard",
    component: SettingsSupportCard,
    render: template,
    beforeEach: installFormat("windows_setup"),
  });
</script>

{#snippet template()}
  <div class="w-[44rem] max-w-full">
    <SettingsSupportCard />
  </div>
{/snippet}

<Story name="Default" />
<Story name="Store build" beforeEach={installFormat("msix")} />
<Story name="Narrow">
  {#snippet template()}
    <div class="w-[20rem] max-w-full">
      <SettingsSupportCard />
    </div>
  {/snippet}
</Story>
