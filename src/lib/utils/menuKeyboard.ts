// Shared keyboard navigation for WAI-ARIA menu surfaces (ContextMenu and ContextMenuSubmenu flyouts).

const MENU_ITEM_SELECTOR = '[role="menuitem"], [role="menuitemcheckbox"], [role="menuitemradio"]';

/** Return all enabled menu items belonging directly to `menuEl` in DOM order. */
export function getEnabledMenuItems(menuEl: HTMLElement): HTMLElement[] {
  return Array.from(menuEl.querySelectorAll<HTMLElement>(MENU_ITEM_SELECTOR)).filter(
    (el) =>
      el.closest('[role="menu"]') === menuEl &&
      !el.hasAttribute("disabled") &&
      el.getAttribute("aria-disabled") !== "true",
  );
}

/** Focus a menu item without scrolling the viewport and keep it visible inside a scrolling menu. */
function focusMenuItem(item: HTMLElement | undefined): boolean {
  if (!item) return false;
  item.focus({ preventScroll: true });
  item.scrollIntoView?.({ block: "nearest" });
  return true;
}

/**
 * Focus the first enabled item inside `menuEl`, or `menuEl` itself if it has no enabled items.
 */
export function focusFirstMenuItem(menuEl: HTMLElement | null): boolean {
  if (!menuEl) return false;
  const items = getEnabledMenuItems(menuEl);
  if (items.length > 0) {
    return focusMenuItem(items[0]);
  }
  menuEl.focus({ preventScroll: true });
  return true;
}

/**
 * Handle vertical menu navigation keys (`ArrowDown`, `ArrowUp`, `Home`, `End`) inside `menuEl`.
 * Returns `true` when the key was handled (and `preventDefault` + `stopPropagation` were called).
 */
export function handleMenuNavigationKey(e: KeyboardEvent, menuEl: HTMLElement | null): boolean {
  if (!menuEl) return false;
  if (e.ctrlKey || e.metaKey || e.altKey) return false;

  const items = getEnabledMenuItems(menuEl);
  if (items.length === 0) return false;

  const active = document.activeElement as HTMLElement | null;
  const currentIndex = active ? items.indexOf(active) : -1;

  let targetIndex: number;
  switch (e.key) {
    case "ArrowDown":
      targetIndex = currentIndex === -1 ? 0 : (currentIndex + 1) % items.length;
      break;
    case "ArrowUp":
      targetIndex =
        currentIndex === -1 ? items.length - 1 : (currentIndex - 1 + items.length) % items.length;
      break;
    case "Home":
      targetIndex = 0;
      break;
    case "End":
      targetIndex = items.length - 1;
      break;
    default:
      return false;
  }

  e.preventDefault();
  e.stopPropagation();
  return focusMenuItem(items[targetIndex]);
}
