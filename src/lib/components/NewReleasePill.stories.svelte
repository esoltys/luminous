<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import { fn } from "storybook/test";
  import NewReleasePill from "./NewReleasePill.svelte";
  import type { FreshReleaseItem } from "../types";

  // New releases by an artist, on their artist page: up to three pills, each
  // linking to the release on MusicBrainz, and each dismissable.
  function release(name: string, date: string, id: string): FreshReleaseItem {
    return {
      release_group_mbid: id,
      release_mbid: null,
      release_name: name,
      artist_key: "boards of canada",
      artist_name: "Boards of Canada",
      artist_mbid: "00000000-0000-4000-8000-0000000000b1",
      release_date: date,
      primary_type: "Album",
      artist_plays_90d: 40,
    };
  }

  const { Story } = defineMeta({
    title: "Primitives/NewReleasePill",
    component: NewReleasePill,
    parameters: { ...a11yWaivers({ "color-contrast": { issue: 2645 } }) },
    args: {
      releases: [release("Inferno", "2026-11-14", "a1b2c3d4-0000-4000-8000-000000000001")],
      onDismiss: fn(),
    },
  });
</script>

<Story name="One release" />
<Story
  name="Several releases"
  args={{
    releases: [
      release("Inferno", "2026-11-14", "a1b2c3d4-0000-4000-8000-000000000001"),
      release("Tape Archive Vol. 2", "2026-10-02", "a1b2c3d4-0000-4000-8000-000000000002"),
      release("Live at the Cottage", "2026-09-19", "a1b2c3d4-0000-4000-8000-000000000003"),
    ],
  }}
/>
