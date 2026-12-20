<!--
  @component
  Keeps a controlled component's Storybook story interactive in both Canvas and
  inline Docs `<Stories />` blocks.

  In `@storybook/addon-docs`, inline stories on a Docs page do not re-render when
  `updateArgs` emits `UPDATE_STORY_ARGS` (only the Primary preview, Canvas, and
  `inline: false` iframe stories do). Giving each story its own `ControlledStory`
  instance provides per-story `$state` overrides for immediate local reactivity
  while still forwarding `updateArgs` so Controls and Canvas stay in sync.
  External Controls edits clear the matching local override so Controls remain
  authoritative.
-->
<script lang="ts" generics="T extends object">
  import type { Snippet } from "svelte";
  import { untrack } from "svelte";
  import { updateArgs } from "./storyArgs";

  interface Props {
    args: T;
    context: { id: string };
    children: Snippet<[T, (patch: Partial<T>) => void]>;
  }

  let { args, context, children }: Props = $props();

  let overrides = $state<Partial<T>>({});
  let prevArgs: Partial<T> = {};

  // Clear any local override whose arg changed externally (e.g. Controls panel),
  // before the child renders so Controls remain authoritative.
  $effect.pre(() => {
    const next: Partial<T> = {};
    let changed = false;
    for (const key of Object.keys(overrides) as (keyof T)[]) {
      if (!Object.is(args[key], prevArgs[key])) {
        changed = true;
      } else {
        next[key] = overrides[key];
      }
    }
    prevArgs = { ...args };
    if (changed) {
      untrack(() => {
        overrides = next;
      });
    }
  });

  let merged = $derived({ ...args, ...overrides } as T);

  function set(patch: Partial<T>) {
    overrides = { ...overrides, ...patch };
    updateArgs(context, patch);
  }
</script>

{@render children(merged, set)}
