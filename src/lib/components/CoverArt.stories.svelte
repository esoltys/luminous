<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import CoverArt from "./CoverArt.svelte";

  // A radio station's logo in the immersive view (#3241). The logos are static files
  // served by Storybook, so the stories show each size without the app.
  const logo = (name: string) => `${window.location.origin}/brand/station-logo-${name}.svg`;

  const { Story } = defineMeta({
    title: "Primitives/CoverArt/Immersive radio logo",
    component: CoverArt,
    render: template,
    args: { logo: "large" },
  });
</script>

{#snippet template(args: { logo: string })}
  <div class="relative w-[380px] h-[380px] overflow-hidden border border-brand-border/40">
    <CoverArt
      songId={undefined}
      artManual={logo(args.logo)}
      seed="uuid-station-1"
      sizeClass="w-full h-full"
      fullResolution
      contain
    />
  </div>
{/snippet}

<Story name="Large logo fills the frame" args={{ logo: "large" }} />
<Story name="Small logo in the corner" args={{ logo: "small" }} />
<Story name="Transparent logo in the corner" args={{ logo: "transparent" }} />
<Story name="Too small, bokeh alone" args={{ logo: "tiny" }} />
