<!--
  @component
  Phosphor icon defaults for everything inside it: the duotone weight, and
  hidden from assistive technology. Wraps the app shell (+layout.svelte) and
  every Storybook story (.storybook/preview.ts), so stories draw icons as the
  app does.

  Icons are decorative by default because the control around an icon carries
  the name (a button's aria-label or text); Phosphor itself renders each icon
  as an unnamed `role="img"`, which screen readers announce as "image". An icon
  that is the only carrier of meaning passes `aria-hidden={false}` and an
  `aria-label` of its own.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { IconContext } from "phosphor-svelte";

  let { children }: { children: Snippet } = $props();
</script>

<IconContext values={{ weight: "duotone", "aria-hidden": "true" }}>
  {@render children()}
</IconContext>
