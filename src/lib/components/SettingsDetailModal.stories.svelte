<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import { MusicNotesIcon } from "phosphor-svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import SettingsDetailSection from "./SettingsDetailSection.svelte";
  import SettingsStatusLine from "./SettingsStatusLine.svelte";

  // The dialog opened from a SettingsOverviewCard: header from the shared status, sections in the body.
  const { Story } = defineMeta({
    title: "Primitives/SettingsDetailModal",
    component: SettingsDetailModal,
    render: template,
    parameters: { layout: "fullscreen", docs: { story: { inline: false, height: "480px" } } },
    args: {
      title: "ListenBrainz",
      status: { kind: "ok", text: "Connected as eric" },
      onClose: fn(),
    },
  });
</script>

{#snippet template(args: Omit<ComponentProps<typeof SettingsDetailModal>, "children" | "icon">)}
  <SettingsDetailModal {...args}>
    {#snippet icon()}
      <MusicNotesIcon class="w-4 h-4 text-brand-text-primary" aria-hidden="true" />
    {/snippet}
    <SettingsDetailSection title="Account">
      <SettingsStatusLine status={args.status} />
    </SettingsDetailSection>
    <SettingsDetailSection title="Scrobbling">
      <p class="text-sm text-brand-text-secondary">
        Plays are sent once you have listened to half a song.
      </p>
    </SettingsDetailSection>
  </SettingsDetailModal>
{/snippet}

<Story name="Connected" />
<Story name="Not connected" args={{ status: { kind: "off", text: "Not connected" } }} />
<Story name="Wide" args={{ size: "xl" }} />
