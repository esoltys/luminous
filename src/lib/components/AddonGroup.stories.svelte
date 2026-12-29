<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import AddonGroup from "./AddonGroup.svelte";
  import AddonRowCard from "./AddonRowCard.svelte";
  import AddonActionButton from "./AddonActionButton.svelte";
  import { ADDON_BUNDLES } from "../addons/catalog";
  import { addonsStore, type AddonState } from "../stores/addons.svelte";
  import { i18n } from "../stores/i18n.svelte";

  // Full-width container for an add-on bundle or media showcase, with title and Add-on badge
  // on the left and Owned on the top-right.
  const bundle = ADDON_BUNDLES[0];

  function bundleState(state: AddonState) {
    return () => {
      const previous = bundle.items.map(
        (item) => [item.id, addonsStore.statuses[item.id]] as const,
      );
      for (const item of bundle.items) addonsStore.statuses[item.id] = { state };
      return () => {
        for (const [id, prev] of previous) {
          if (prev) addonsStore.statuses[id] = prev;
          else delete addonsStore.statuses[id];
        }
      };
    };
  }

  const { Story } = defineMeta({
    title: "Cards/AddonGroup",
    component: AddonGroup,
    render: template,
    args: {
      id: bundle.id,
      title: i18n.t(bundle.nameKey),
      description: i18n.t(bundle.descriptionKey),
      state: "owned",
    },
    parameters: {
      docs: { story: { inline: false, height: "360px" } },
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof AddonGroup>)}
  <div class="w-[42rem] max-w-full">
    <AddonGroup {...args}>
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
        {#each bundle.items as item (item.id)}
          <AddonRowCard
            id={item.id}
            name={item.name}
            description={i18n.t(item.descriptionKey)}
            art={item.art}
          />
        {/each}
      </div>

      {#snippet footer()}
        <AddonActionButton addonId={bundle.items[0]?.id ?? ""} state={args.state} />
      {/snippet}
    </AddonGroup>
  </div>
{/snippet}

<Story name="Not owned" args={{ state: "unowned" }} beforeEach={bundleState("unowned")} />
<Story name="Downloading" args={{ state: "downloading" }} beforeEach={bundleState("downloading")} />
<Story name="Owned" args={{ state: "owned" }} beforeEach={bundleState("owned")} />
