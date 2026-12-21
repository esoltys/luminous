<!--
  @component
  The shared keyboard and screen reader model for a clickable card or row (#2639).

  The card is a plain container holding one real `<button data-card-primary>` stretched over it. The button is the
  card's primary action and its accessible name is `label`, so Tab reaches it, Enter and Space
  activate it, and a screen reader announces "<label>, button". The visible content is rendered
  after the button rather than inside it, so a link, rating or menu button on the card is a
  sibling rather than a nested interactive element: give each such control `relative z-10` to
  lift it above the stretched button.

  - `onclick` runs for a click and for Enter / Space.
  - `ondblclick` and `oncontextmenu` listen on the whole card, so a right-click on an inner
    control still opens the card's menu. Shift+F10 and the Menu key dispatch a native
    `contextmenu` event from the focused button, which reaches the same handler.
  - Double-click has no keyboard shortcut of its own: its action belongs in the context menu.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import type { Attachment } from "svelte/attachments";
  import { coverDropTarget } from "../utils/coverDropTarget";
  import type { LabelledCoverTarget } from "../types/coverTarget";

  interface Props extends Omit<HTMLAttributes<HTMLDivElement>, "children" | "onclick"> {
    /** Accessible name of the primary action, e.g. "Abbey Road, The Beatles". */
    label: string;
    onclick?: (e: MouseEvent) => void;
    ondblclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
    /** Keeps the card visible but takes it out of the tab order and ignores activation. */
    disabled?: boolean;
    /** Makes the card accept a dropped image as its cover art (#2748). */
    coverTarget?: LabelledCoverTarget;
    children: Snippet;
  }

  let {
    label,
    onclick,
    ondblclick,
    oncontextmenu,
    disabled = false,
    coverTarget,
    class: className = "",
    children,
    ...rest
  }: Props = $props();

  // Whole-card pointer listeners are attached as an attachment rather than as `on*` attributes:
  // the container is deliberately not interactive (the button is), and the attributes would
  // need an a11y suppression for exactly the problem this component solves.
  const cardEvents: Attachment<HTMLElement> = (node) => {
    const dbl = (e: MouseEvent) => ondblclick?.(e);
    const ctx = (e: MouseEvent) => oncontextmenu?.(e);
    node.addEventListener("dblclick", dbl);
    node.addEventListener("contextmenu", ctx);
    return () => {
      node.removeEventListener("dblclick", dbl);
      node.removeEventListener("contextmenu", ctx);
    };
  };
</script>

<div
  {@attach cardEvents}
  {@attach coverDropTarget(coverTarget)}
  class="group relative {className}"
  {...rest}
>
  <button
    type="button"
    data-card-primary
    {disabled}
    {onclick}
    aria-label={label}
    class="absolute inset-0 z-[5] w-full rounded-[inherit] focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-accent {disabled
      ? 'cursor-not-allowed'
      : 'cursor-pointer'}"
  ></button>
  {@render children()}
</div>
