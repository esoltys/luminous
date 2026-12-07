import { describe, it, expect, beforeEach, afterEach } from "vitest";
import { getEnabledMenuItems, handleMenuNavigationKey } from "./menuKeyboard";

function buildMenu(html: string): HTMLElement {
  const menu = document.createElement("div");
  menu.setAttribute("role", "menu");
  menu.tabIndex = -1;
  menu.innerHTML = html;
  document.body.appendChild(menu);
  return menu;
}

describe("menuKeyboard", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("collects enabled menuitem, menuitemcheckbox, and menuitemradio elements", () => {
    const menu = buildMenu(`
      <button role="menuitem">Play</button>
      <hr role="separator" />
      <button role="menuitem" disabled>Disabled</button>
      <button role="menuitemcheckbox" aria-checked="true">Shuffle</button>
      <button role="menuitemradio" aria-checked="false" aria-disabled="true">Disabled radio</button>
      <button role="menuitemradio" aria-checked="true">Repeat</button>
    `);

    const items = getEnabledMenuItems(menu);
    expect(items.map((el) => el.textContent)).toEqual(["Play", "Shuffle", "Repeat"]);
  });

  describe("handleMenuNavigationKey", () => {
    let menu: HTMLElement;
    let items: HTMLElement[];

    beforeEach(() => {
      menu = buildMenu(`
        <button role="menuitem">First</button>
        <button role="menuitem" disabled>Skipped</button>
        <button role="menuitem">Second</button>
        <button role="menuitem">Third</button>
      `);
      items = getEnabledMenuItems(menu);
      menu.focus();
    });

    it("moves from menu container to first item on ArrowDown and last item on ArrowUp", () => {
      const down = new KeyboardEvent("keydown", {
        key: "ArrowDown",
        bubbles: true,
        cancelable: true,
      });
      expect(handleMenuNavigationKey(down, menu)).toBe(true);
      expect(down.defaultPrevented).toBe(true);
      expect(document.activeElement).toBe(items[0]);

      menu.focus();
      const up = new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true, cancelable: true });
      expect(handleMenuNavigationKey(up, menu)).toBe(true);
      expect(document.activeElement).toBe(items[2]);
    });

    it("wraps around on ArrowDown and ArrowUp and skips disabled items", () => {
      items[0].focus();
      handleMenuNavigationKey(
        new KeyboardEvent("keydown", { key: "ArrowDown", cancelable: true }),
        menu,
      );
      expect(document.activeElement).toBe(items[1]);

      handleMenuNavigationKey(
        new KeyboardEvent("keydown", { key: "ArrowDown", cancelable: true }),
        menu,
      );
      expect(document.activeElement).toBe(items[2]);

      handleMenuNavigationKey(
        new KeyboardEvent("keydown", { key: "ArrowDown", cancelable: true }),
        menu,
      );
      expect(document.activeElement).toBe(items[0]);

      handleMenuNavigationKey(
        new KeyboardEvent("keydown", { key: "ArrowUp", cancelable: true }),
        menu,
      );
      expect(document.activeElement).toBe(items[2]);
    });

    it("jumps to first and last items on Home and End", () => {
      items[1].focus();
      handleMenuNavigationKey(
        new KeyboardEvent("keydown", { key: "Home", cancelable: true }),
        menu,
      );
      expect(document.activeElement).toBe(items[0]);

      handleMenuNavigationKey(new KeyboardEvent("keydown", { key: "End", cancelable: true }), menu);
      expect(document.activeElement).toBe(items[2]);
    });

    it("ignores modifier chords and unrelated keys", () => {
      items[0].focus();
      expect(
        handleMenuNavigationKey(
          new KeyboardEvent("keydown", { key: "ArrowDown", ctrlKey: true, cancelable: true }),
          menu,
        ),
      ).toBe(false);
      expect(
        handleMenuNavigationKey(
          new KeyboardEvent("keydown", { key: "Enter", cancelable: true }),
          menu,
        ),
      ).toBe(false);
      expect(document.activeElement).toBe(items[0]);
    });
  });
});
