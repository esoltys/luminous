<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import AddonRowCard from "./AddonRowCard.svelte";
  import { ADDON_CATALOG } from "../addons/catalog";
  import { addonsStore, type AddonState } from "../stores/addons.svelte";
  import { i18n } from "../stores/i18n.svelte";

  // Compact add-on row card used standalone (Mothman) and inside AddonGroup (bundle items).
  const entry = ADDON_CATALOG[0];

  function addonState(state: AddonState) {
    return () => {
      const previous = addonsStore.statuses[entry.id];
      addonsStore.statuses[entry.id] = { state };
      return () => {
        if (previous) addonsStore.statuses[entry.id] = previous;
        else delete addonsStore.statuses[entry.id];
      };
    };
  }

  const { Story } = defineMeta({
    title: "Cards/AddonRowCard",
    component: AddonRowCard,
    render: template,
    args: {
      id: entry.id,
      name: entry.name,
      description: i18n.t(entry.descriptionKey),
      art: entry.art,
      pixelated: true,
      standalone: true,
      colors: entry.colors,
      adaptToTheme: entry.adaptToTheme ?? false,
    },
    parameters: {
      docs: { story: { inline: false, height: "220px" } },
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof AddonRowCard>)}
  <div class="w-80">
    <AddonRowCard {...args} />
  </div>
{/snippet}

<Story name="Not owned" beforeEach={addonState("unowned")} />
<Story name="Downloading" beforeEach={addonState("downloading")} />
<Story name="Owned" beforeEach={addonState("owned")} />
