<!--
  @component
  A pill-shaped tab row with a sliding accent indicator. The parent owns the selected `value` and passes the already-translated `options`.
-->
<script lang="ts" generics="T extends string">
  import { onMount } from "svelte";

  interface TabOption {
    value: T;
    label: string;
    title?: string;
  }

  interface Props {
    options: TabOption[];
    value: T;
    onchange: (value: T) => void;
    ariaLabel: string;
    disabled?: boolean;
  }

  let { options, value, onchange, ariaLabel, disabled = false }: Props = $props();

  let tabElements = $state<Record<string, HTMLButtonElement>>({});
  let indicatorStyle = $state({ left: 2, width: 0, opacity: 0 });
  let mounted = $state(false);

  function updateIndicator() {
    const el = tabElements[value];
    if (el) {
      indicatorStyle = {
        left: el.offsetLeft,
        width: el.offsetWidth,
        opacity: 1,
      };
    }
  }

  onMount(() => {
    const handleResize = () => updateIndicator();
    window.addEventListener("resize", handleResize);
    return () => {
      window.removeEventListener("resize", handleResize);
    };
  });

  $effect(() => {
    if (tabElements[value]) {
      updateIndicator();
      if (!mounted) {
        requestAnimationFrame(() => {
          mounted = true;
        });
      }
    }
  });
</script>

<div
  class="relative flex items-center gap-0.5 p-0.5 rounded-full border border-brand-border bg-brand-main/40 shrink-0 select-none"
  role="tablist"
  aria-label={ariaLabel}
>
  <!-- Sliding active indicator -->
  <div
    class="absolute top-0.5 bottom-0.5 bg-brand-accent rounded-full shadow-sm pointer-events-none {mounted
      ? 'transition-[left,width] duration-200 ease-out'
      : 'transition-none'}"
    style="left: {indicatorStyle.left}px; width: {indicatorStyle.width}px; opacity: {indicatorStyle.opacity};"
    aria-hidden="true"
  ></div>

  {#each options as m (m.value)}
    <button
      bind:this={tabElements[m.value]}
      type="button"
      role="tab"
      aria-selected={value === m.value}
      {disabled}
      title={m.title}
      onclick={() => onchange(m.value)}
      class="relative z-10 px-2.5 py-1 rounded-full text-[11px] font-semibold whitespace-nowrap transition-colors duration-200 disabled:opacity-50 disabled:cursor-not-allowed
        {value === m.value
        ? 'text-brand-accent-contrast'
        : 'text-brand-text-secondary hover:text-brand-text-primary'}"
    >
      {m.label}
    </button>
  {/each}
</div>
