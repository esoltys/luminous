<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { MusicNotesIcon } from "phosphor-svelte";
  import SettingsOverviewCard from "./SettingsOverviewCard.svelte";

  // The overview card for one service on Settings → Integrations / Sources. Status is passed in:
  // ok, off or attention, always an icon plus words.
  const { Story } = defineMeta({
    title: "Cards/SettingsOverviewCard",
    component: SettingsOverviewCard,
    render: template,
    args: {
      title: "ListenBrainz",
      blurb: "Send your plays to ListenBrainz and get recommendations.",
      status: { kind: "ok", text: "Connected as eric" },
      icon: logo,
    },
  });
</script>

{#snippet logo()}
  <MusicNotesIcon class="w-5 h-5 text-brand-text-primary" aria-hidden="true" />
{/snippet}

{#snippet template(args: ComponentProps<typeof SettingsOverviewCard>)}
  <div class="w-72">
    <SettingsOverviewCard {...args} />
  </div>
{/snippet}

<Story name="Ok" />
<Story name="Off" args={{ status: { kind: "off", text: "Not connected" } }} />
<Story name="Attention" args={{ status: { kind: "attention", text: "Sign in again" } }} />
<Story name="Disabled" args={{ disabled: true }} />
<Story name="With badge" args={{ badge: "Read/write" }} />
<Story
  name="Long text (German)"
  args={{
    title: "Musikbibliotheksverwaltungsdienst",
    blurb:
      "Sende deine Wiedergaben an den Dienst und erhalte personalisierte Empfehlungen für neue Künstler.",
    status: { kind: "ok", text: "Verbunden als eric.mustermann@beispiel.de" },
  }}
/>
