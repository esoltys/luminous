<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import { FolderSimple } from "phosphor-svelte";

  const { Story } = defineMeta({
    title: "Primitives/Modal",
    component: Modal,
    render: template,
    parameters: { layout: "fullscreen" },
    args: { onClose: fn(), closeOnBackdropClick: true, maxWidth: "max-w-lg" },
  });
</script>

{#snippet template(args: Omit<ComponentProps<typeof Modal>, "children" | "icon">)}
  <Modal {...args}>
    {#snippet icon()}
      <FolderSimple class="w-4 h-4 text-brand-accent-text" />
    {/snippet}
    <div class="p-6 space-y-4">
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

<Story name="Confirmation" args={{ title: "Remove from library?" }} />
<Story name="With subtitle" args={{ title: "Edit folder", subtitle: "D:\Music\Lossless" }} />
<Story name="Wide" args={{ title: "Remove from library?", maxWidth: "max-w-3xl" }} />
