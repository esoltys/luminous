import { tick } from "svelte";

/**
 * Scrolls a settings row into view and focuses its primary switch control after Svelte flushes
 * pending DOM updates.
 */
export function focusSettingToggle(el: HTMLElement | null | undefined): void {
  if (!el) return;
  tick().then(() => {
    requestAnimationFrame(() => {
      el.scrollIntoView?.({ block: "center" });
      el.querySelector<HTMLButtonElement>("button[role='switch']")?.focus();
    });
  });
}
