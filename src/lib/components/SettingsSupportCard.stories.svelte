<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import SettingsSupportCard from "./SettingsSupportCard.svelte";

  const { Story } = defineMeta({
    title: "Settings/SettingsSupportCard",
    component: SettingsSupportCard,
    render: template,
    args: { showStoreNote: true },
  });
</script>

{#snippet template(args: { showStoreNote?: boolean })}
  <div class="w-[44rem] max-w-full">
    <SettingsSupportCard {...args} />
  </div>
{/snippet}

<!-- Every build except the Microsoft Store build, which already has the add-ons in Settings. -->
<Story name="Default" />
<Story name="Store build" args={{ showStoreNote: false }} />
<Story name="Narrow">
  {#snippet template(args)}
    <div class="w-[20rem] max-w-full">
      <SettingsSupportCard {...args} />
    </div>
  {/snippet}
</Story>
