<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import Input from "./Input.svelte";
  import { MagnifyingGlassIcon as Search } from "phosphor-svelte";
  import X from "./XIcon.svelte";

  const { Story } = defineMeta({
    title: "Primitives/Input",
    component: Input,
    args: { placeholder: "Album title", value: "", size: "md", disabled: false },
    argTypes: {
      size: { control: "inline-radio", options: ["md", "sm"] },
      surface: { control: "inline-radio", options: ["main", "sidebar"] },
    },
  });
</script>

<Story name="Empty" />
<Story name="With value" args={{ value: "In Rainbows" }} />
<Story name="Small" args={{ size: "sm", value: "2007" }} />
<Story name="Pill search" args={{ pill: true, placeholder: "Search your library" }} />
<Story name="With icons">
  {#snippet template(args)}
    <Input {...args} value="Radio Paradise" placeholder="Search stations">
      {#snippet leading()}
        <Search class="w-4 h-4" />
      {/snippet}
      {#snippet trailing()}
        <button
          type="button"
          aria-label="Clear search"
          class="w-6 h-6 inline-flex items-center justify-center rounded-full text-brand-text-secondary hover:text-brand-text-primary transition-colors"
        >
          <X class="w-3.5 h-3.5" />
        </button>
      {/snippet}
    </Input>
  {/snippet}
</Story>
<Story name="Disabled" args={{ value: "Read-only", disabled: true }} />
