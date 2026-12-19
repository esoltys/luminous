<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import BackgroundTasksCard from "./BackgroundTasksCard.svelte";

  const noop = () => {};

  const { Story } = defineMeta({
    title: "Cards/BackgroundTasksCard",
    component: BackgroundTasksCard,
    render: template,
    args: {
      tasks: [
        {
          id: "loudness",
          label: "Loudness normalization",
          remaining: 1240,
          total: 4330,
          linkLabel: "Equalizer settings",
          onNavigate: noop,
        },
        {
          id: "tempo-key",
          label: "Detect tempo and key",
          detail: "Fills in empty BPM and key tags",
          remaining: 2814,
          total: 4234,
          linkLabel: "General settings",
          onNavigate: noop,
        },
        {
          id: "sync-key",
          label: "Background sync key hashing",
          remaining: 3870,
          total: 4382,
          linkLabel: "Scanning settings",
          onNavigate: noop,
        },
      ],
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof BackgroundTasksCard>)}
  <div class="max-w-3xl">
    <BackgroundTasksCard {...args} />
  </div>
{/snippet}

<Story name="All three active" />

<Story
  name="Single task"
  args={{
    tasks: [
      {
        id: "loudness",
        label: "Loudness normalization",
        remaining: 1240,
        total: 4330,
        linkLabel: "Equalizer settings",
        onNavigate: noop,
      },
    ],
  }}
/>

<Story
  name="One song remaining"
  args={{
    tasks: [
      {
        id: "sync-key",
        label: "Background sync key hashing",
        remaining: 1,
        total: 4382,
        linkLabel: "Scanning settings",
        onNavigate: noop,
      },
    ],
  }}
/>

<Story
  name="Songs could not be read"
  args={{
    tasks: [
      {
        id: "sync-key",
        label: "Background sync key hashing",
        remaining: 0,
        total: 4156,
        unreadable: 11,
        linkLabel: "Scanning settings",
        onNavigate: noop,
      },
    ],
  }}
/>
