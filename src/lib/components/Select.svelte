<!--
  @component
  The app's dropdown, a themed native `<select>`. It always applies the appearance reset and draws its own chevron (flipped for right-to-left), so the browser's widget never paints over the theme. Pass the `<option>`s as children.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { i18n } from "../stores/i18n.svelte";

  interface Props {
    value: string;
    onchange: (e: Event & { currentTarget: HTMLSelectElement }) => void;
    id?: string;
    ariaLabel?: string;
    disabled?: boolean;
    /** Color/spacing classes — the caller owns these; appearance reset and the chevron are always applied here. */
    class?: string;
    /** Inline-end inset of the chevron icon, matched to the select's own inline-end padding. Defaults to the standard 0.625rem/pe-8 pairing. */
    chevronPosition?: string;
    children: Snippet;
  }

  let {
    value,
    onchange,
    id,
    ariaLabel,
    disabled = false,
    class: className = "",
    chevronPosition = "0.625rem",
    children,
  }: Props = $props();

  let selectEl = $state<HTMLSelectElement | null>(null);

  // Re-apply `value` when <option> children arrive asynchronously (e.g. directory facets).
  $effect(() => {
    const el = selectEl;
    const target = value;
    if (!el) return;
    const syncValue = () => {
      if (el.value !== target && Array.from(el.options).some((opt) => opt.value === target)) {
        el.value = target;
      }
    };
    syncValue();
    const observer = new MutationObserver(syncValue);
    observer.observe(el, { childList: true, subtree: true });
    return () => observer.disconnect();
  });
</script>

<!--
  Every native <select> needs appearance-none (or the browser paints its own
  widget over our theme colors instead of respecting them — see #147) plus a
  manually-drawn chevron to replace the native arrow that appearance-none
  removes. Owning both here means no call site can forget either one. The
  disabled look (dimmed, not-allowed cursor) is owned here for the same reason,
  matching Button and Input.
-->
<select
  bind:this={selectEl}
  {id}
  aria-label={ariaLabel}
  {disabled}
  {value}
  {onchange}
  class="appearance-none -webkit-appearance-none disabled:opacity-50 disabled:cursor-not-allowed {className}"
  style="background-image: url(&quot;data:image/svg+xml;charset=utf-8,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20' fill='none'%3E%3Cpath stroke='%239ca3af' stroke-linecap='round' stroke-linejoin='round' stroke-width='1.5' d='m6 8 4 4 4-4'/%3E%3C/svg%3E&quot;); background-position: {i18n.isRtl
    ? 'left'
    : 'right'} {chevronPosition} center; background-repeat: no-repeat; background-size: 1.25em;"
>
  {@render children()}
</select>
