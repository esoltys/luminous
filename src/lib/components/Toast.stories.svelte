<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import Toast from "./Toast.svelte";
  import Button from "./Button.svelte";
  import { toastStore } from "../stores/toast.svelte";

  // Toast renders the app-wide toast stack, so these stories drive it through
  // toastStore the way the app does rather than through props. The stack stays
  // hidden until notification preferences load, which the app layout starts at
  // boot; here they load from the fake backend's empty settings (all defaults).
  void toastStore.loadPreferences();

  const { Story } = defineMeta({
    title: "Primitives/Toast",
    component: Toast,
    parameters: { layout: "fullscreen" },
    // The store outlives a story when the sidebar switches stories in the same
    // frame, so start each one with an empty stack.
    beforeEach: () => {
      for (const { id } of [...toastStore.messages]) toastStore.dismiss(id);
    },
  });
</script>

{#snippet trigger(label: string, show: () => void)}
  <div class="p-6">
    <Button onclick={show}>{label}</Button>
  </div>
  <Toast />
{/snippet}

<Story name="Confirmation" asChild>
  {@render trigger("Show confirmation", () => toastStore.show("Added 12 songs to the queue"))}
</Story>
<Story name="Error" asChild>
  {@render trigger("Show error", () =>
    toastStore.show("Couldn't reach the MusicBrainz server", "error"),
  )}
</Story>
<Story name="Milestone" asChild>
  {@render trigger("Show milestone", () =>
    toastStore.celebrate("You've played 1,000 songs this year", "star"),
  )}
</Story>
<!-- With reduced motion the toast still arrives and celebrates, gently: it
     fades in rather than flying in, the star fades up instead of bouncing,
     and an error fades instead of shaking. Fewer and gentler, never zero
     (docs/UI_CONVENTIONS.md). -->
<Story name="Milestone, reduced motion" asChild globals={{ reducedMotion: "reduce" }}>
  {@render trigger("Show milestone", () =>
    toastStore.celebrate("You've played 1,000 songs this year", "star"),
  )}
</Story>
<Story name="Error, reduced motion" asChild globals={{ reducedMotion: "reduce" }}>
  {@render trigger("Show error", () =>
    toastStore.show("Couldn't reach the MusicBrainz server", "error"),
  )}
</Story>
