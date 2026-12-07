import type { StorybookConfig } from "@storybook/sveltekit";

// Stories sit beside their components, like the .test.ts files. Storybook runs
// the project's own vite.config.js (SvelteKit + Tailwind plugins), so stories
// compile exactly as the app does.
const config: StorybookConfig = {
  stories: ["../src/**/*.stories.svelte"],
  addons: ["@storybook/addon-docs", "@storybook/addon-a11y", "@storybook/addon-vitest"],
  // Groups in a fixed order, building blocks first. Within a group, components
  // are A-Z by title (not file path, so radio/ cards sort in with the rest), and
  // each component's stories keep the order its file lists them in.
  storySorts: [
    { method: "alphabetical", order: ["Foundations", "Navigation", "Primitives", "Cards"] },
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
