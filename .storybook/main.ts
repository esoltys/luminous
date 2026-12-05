import type { StorybookConfig } from "@storybook/sveltekit";

// Stories sit beside their components, like the .test.ts files. Storybook runs
// the project's own vite.config.js (SvelteKit + Tailwind plugins), so stories
// compile exactly as the app does.
const config: StorybookConfig = {
  stories: ["../src/**/*.stories.svelte"],
  addons: ["@storybook/addon-docs"],
  framework: {
    name: "@storybook/sveltekit",
    options: {},
  },
  core: {
    disableTelemetry: true,
  },
};

export default config;
