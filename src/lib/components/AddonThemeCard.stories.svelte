<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import AddonThemeCard from "./AddonThemeCard.svelte";
  import { ADDON_CATALOG } from "../addons/catalog";
  import { addonsStore, type AddonState } from "../stores/addons.svelte";

  // A theme add-on in Settings: its palette, Store art and the action for
  // where the user is with it (buy, downloading, use). The backend reports
  // each add-on's state; with no backend, each story sets it in addonsStore.
  const entry = ADDON_CATALOG[0];

  function addonState(state: AddonState) {
    return () => {
      addonsStore.statuses[entry.id] = { state };
      return () => {
        delete addonsStore.statuses[entry.id];
      };
    };
  }

  const { Story } = defineMeta({
    title: "Cards/AddonThemeCard",
    component: AddonThemeCard,
    render: template,
    args: { entry },
  });
</script>

{#snippet template(args: { entry: typeof entry })}
  <div class="w-80">
    <AddonThemeCard {...args} />
  </div>
{/snippet}

<Story name="Not owned" beforeEach={addonState("unowned")} />
<Story name="Downloading" beforeEach={addonState("downloading")} />
<Story name="Owned" beforeEach={addonState("owned")} />
