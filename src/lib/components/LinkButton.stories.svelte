<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import LinkButton from "./LinkButton.svelte";

  // A button that reads as a link inside text, such as the artist name on an
  // album card that opens the artist.
  const { Story } = defineMeta({
    title: "Primitives/LinkButton",
    component: LinkButton,
    render: template,
    args: { onclick: fn(), title: "Open Boards of Canada" },
  });
</script>

{#snippet template(args: { onclick: (e: MouseEvent) => void; title?: string })}
  <p class="text-sm text-brand-text-secondary">
    Music Has the Right to Children, by <LinkButton {...args}>Boards of Canada</LinkButton>
  </p>
{/snippet}

<Story name="In text" />
