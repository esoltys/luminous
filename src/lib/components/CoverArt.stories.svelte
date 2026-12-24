<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import CoverArt from "./CoverArt.svelte";

  // A radio station's logo in the immersive view (#3241). The logos are static files
  // served by Storybook, so the stories show each size without the app. Resolve them
  // against the page, not the origin: the published Storybook lives under
  // /luminous/storybook/, where an origin-rooted path is a 404 (#3247).
  const logo = (name: string) => new URL(`brand/station-logo-${name}.svg`, document.baseURI).href;

  const { Story } = defineMeta({
    title: "Primitives/CoverArt/Immersive radio logo",
    component: CoverArt,
    render: template,
    args: { logo: "large", frame: 380 },
  });
</script>

{#snippet template(args: { logo: string; frame: number })}
  <div
    class="relative overflow-hidden border border-brand-border/40"
    style="width: {args.frame}px; height: {args.frame}px;"
  >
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
<Story name="Fullscreen: smallest logo still shown" args={{ logo: "min", frame: 700 }} />
<Story name="Fullscreen: just below the minimum" args={{ logo: "below", frame: 700 }} />
<Story name="Fullscreen: small logo is dropped" args={{ logo: "small", frame: 700 }} />
