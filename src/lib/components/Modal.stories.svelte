<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";

  const { Story } = defineMeta({
    title: "Primitives/Modal",
    component: Modal,
    render: template,
    parameters: { layout: "fullscreen", ...a11yWaivers({ "color-contrast": { issue: 2645 } }) },
    args: { onClose: fn(), closeOnBackdropClick: true, maxWidth: "max-w-lg" },
  });
</script>

{#snippet template(args: Omit<ComponentProps<typeof Modal>, "children" | "ariaLabelledby">)}
  <Modal {...args} ariaLabelledby="story-modal-title">
    <div class="p-6 space-y-4">
      <h2 id="story-modal-title" class="text-lg font-semibold text-brand-text-primary">
        Remove from library?
      </h2>
      <p class="text-sm text-brand-text-secondary">
        The files stay on disk. You can add the folder again at any time.
      </p>
      <div class="flex justify-end gap-2">
        <Button onclick={args.onClose}>Cancel</Button>
        <Button variant="accent-soft" onclick={args.onClose}>Remove</Button>
      </div>
    </div>
  </Modal>
{/snippet}

<Story name="Confirmation" />
<Story name="Wide" args={{ maxWidth: "max-w-3xl" }} />
