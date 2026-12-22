// The website guide's header and language handling. The pages read fine without
// it. The storage keys and values are the Luminous landing page's (main.js), so a
// choice made on either carries over.
(function () {
  "use strict";

  const LANG_KEY = "luminous-lang";
  const THEME_KEY = "luminous-theme";
  const root = document.documentElement;

  function save(key, value) {
    try {
      localStorage.setItem(key, value);
    } catch {
      // Not persisting is harmless.
    }
  }

  // <lang>/#<any id in the guide> goes to the page holding it.
  function followAnchor() {
    const map = document.getElementById("guide-anchors");
    if (!map || !location.hash) return;
    const anchors = JSON.parse(map.textContent);
    const id = location.hash.slice(1);
    if (Object.hasOwn(anchors, id)) location.replace(anchors[id]);
  }

  function initLanguageMenu() {
    const menu = document.querySelector(".lang-menu");
    menu.addEventListener("click", (e) => {
      const link = e.target.closest("a[data-lang]");
      if (!link) return;
      save(LANG_KEY, link.dataset.lang);
      // Keep the reader's place: anchors are the same in every language.
      link.hash = location.hash;
    });
    document.addEventListener("click", (e) => {
      if (!menu.contains(e.target)) menu.open = false;
    });
    menu.addEventListener("keydown", (e) => {
      if (e.key !== "Escape" || !menu.open) return;
      menu.open = false;
      menu.querySelector("summary").focus();
    });
  }

  function initThemeToggle() {
    const button = document.querySelector(".theme-toggle");
    const systemLight = matchMedia("(prefers-color-scheme: light)");
    const applied = () => root.dataset.theme ?? (systemLight.matches ? "light" : "dark");
    const sync = () => {
      root.dataset.themeApplied = applied();
      button.setAttribute("aria-pressed", String(applied() === "light"));
    };
    button.addEventListener("click", () => {
      root.dataset.theme = applied() === "light" ? "dark" : "light";
      save(THEME_KEY, root.dataset.theme);
      sync();
    });
    systemLight.addEventListener("change", sync);
    button.hidden = false;
    sync();
  }

  followAnchor();
  window.addEventListener("hashchange", followAnchor);
  initLanguageMenu();
  initThemeToggle();
})();
