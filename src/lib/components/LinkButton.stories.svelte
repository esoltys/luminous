<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import { ArrowUpRightIcon as ArrowUpRight, PencilSimpleIcon as Pencil } from "phosphor-svelte";
  import LinkButton from "./LinkButton.svelte";

  // A button that reads as a link inside text or alongside form fields, with
  // plain, accent, and muted tones plus an optional leading or trailing icon.
  const { Story } = defineMeta({
    title: "Primitives/LinkButton",
    component: LinkButton,
    render: template,
    args: { onclick: fn(), title: "Open Boards of Canada" },
  });
</script>

{#snippet template(args: Omit<ComponentProps<typeof LinkButton>, "children">)}
  <p class="text-sm text-brand-text-secondary">
    Music Has the Right to Children, by <LinkButton {...args}>Boards of Canada</LinkButton>
  </p>
{/snippet}

{#snippet pencilIcon()}
  <Pencil class="w-3 h-3" />
{/snippet}

{#snippet externalIcon()}
  <ArrowUpRight class="w-3 h-3" />
{/snippet}

<Story name="In text" />

<Story name="Accent" args={{ tone: "accent", title: "Open ListenBrainz" }}>
  {#snippet template(args: Omit<ComponentProps<typeof LinkButton>, "children">)}
    <p class="text-xs text-brand-text-secondary">
      <LinkButton {...args}>ListenBrainz</LinkButton> is an open music listening history tracker.
    </p>
  {/snippet}
</Story>

<Story name="Muted" args={{ tone: "muted", title: "Open Terms of Service" }}>
  {#snippet template(args: Omit<ComponentProps<typeof LinkButton>, "children">)}
    <p class="text-xs text-brand-text-secondary">
      By continuing you agree to our <LinkButton {...args}>Terms of Service</LinkButton>.
    </p>
  {/snippet}
</Story>

<Story name="With leading icon" args={{ tone: "accent", icon: pencilIcon }}>
  {#snippet template(args: Omit<ComponentProps<typeof LinkButton>, "children">)}
    <LinkButton {...args} class="text-xs">Edit Markdown</LinkButton>
  {/snippet}
</Story>

<Story name="With trailing icon" args={{ tone: "accent", icon: externalIcon, iconPosition: "end" }}>
  {#snippet template(args: Omit<ComponentProps<typeof LinkButton>, "children">)}
    <LinkButton {...args} class="text-xs">Get token</LinkButton>
  {/snippet}
</Story>

<Story name="Disabled" args={{ disabled: true }}>
  {#snippet template(args: Omit<ComponentProps<typeof LinkButton>, "children">)}
    <LinkButton {...args} class="text-xs font-medium text-brand-text-primary">Add</LinkButton>
  {/snippet}
</Story>
