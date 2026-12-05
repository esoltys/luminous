import type { StorybookConfig } from "@storybook/sveltekit";

// Stories sit beside their components, like the .test.ts files. Storybook runs
// the project's own vite.config.js (SvelteKit + Tailwind plugins), so stories
// compile exactly as the app does.
const config: StorybookConfig = {
  stories: ["../src/**/*.stories.svelte"],
  addons: ["@storybook/addon-docs"],
  // Groups in a fixed order, building blocks first. Within a group, components
  // fall in file-name order (A-Z), and each component's stories keep the order
  // its file lists them in.
  storySorts: [{ order: ["Primitives", "Cards", "Navigation"] }],
  framework: {
    name: "@storybook/sveltekit",
    options: {},
  },
  core: {
    disableTelemetry: true,
  },
};

export default config;
