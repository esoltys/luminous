import type { StorybookConfig } from "@storybook/sveltekit";

// Stories sit beside their components, like the .test.ts files. Storybook runs
// the project's own vite.config.js (SvelteKit + Tailwind plugins), so stories
// compile exactly as the app does.
const config: StorybookConfig = {
  stories: ["./Introduction.mdx", "../src/**/*.stories.svelte"],
  addons: ["@storybook/addon-docs", "@storybook/addon-a11y", "@storybook/addon-vitest"],
  staticDirs: [
    { from: "../src/lib/fonts", to: "/fonts" },
    // Never serve this under /assets: that is Vite's build.assetsDir, so both would
    // mkdir storybook-static/assets at once and the build intermittently fails (#3089).
    { from: "./brand", to: "/brand" },
  ],
  // Relative hrefs resolve under both localhost:6006/ and /luminous/storybook/.
  managerHead: (head) => `
    ${head}
    <link rel="stylesheet" href="fonts/expose/expose.css" />
    <link rel="stylesheet" href="fonts/fira-sans/fira-sans.css" />
  `,
  // Groups in a fixed order, landing page then building blocks first. These are
  // the only groups a title may use (scripts/story-titles.test.ts). Within a
  // group, components are A-Z by title (not file path, so radio/ cards sort in
  // with the rest), and each component's stories keep the order its file lists them in.
  storySorts: [
    {
      method: "alphabetical",
      order: [
        "Introduction",
        "Foundations",
        ["Tokens", "Theme", "Typography", "Icons", "Layout", "Motion"],
        "Actions",
        "Inputs",
        "Labels",
        "Feedback",
        "Overlays",
        "Artwork",
        "Cards",
        "Navigation",
        "Playback",
        "Settings",
        "Views",
        "Visualizers",
      ],
    },
  ],
  framework: {
    name: "@storybook/sveltekit",
    options: {},
  },
  core: {
    disableTelemetry: true,
  },
};

export default config;
