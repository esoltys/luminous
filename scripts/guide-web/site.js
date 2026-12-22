// The website guide's header, language handling and sidebar, and the start of
// search. The pages read fine without it. The storage keys and values are the
// Luminous landing page's (main.js), so a choice made on either carries over.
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
    if (!Object.hasOwn(anchors, id)) return;
    // Encoded, and relative from "./", so the page's text cannot name a scheme or a host.
    const section = anchors[id];
    const hash = id === section ? "" : `#${encodeURIComponent(id)}`;
    location.replace(`./${encodeURIComponent(section)}/${hash}`);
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

  function initSidebar() {
    const nav = document.getElementById("guide-nav");
    if (!nav) return; // The contents page has none.
    const reveal = () => {
      const current = nav.querySelector('[aria-current="page"]');
      // Scrolls the sidebar only, never the page.
      const off = current.getBoundingClientRect().top - nav.getBoundingClientRect().top;
      nav.scrollTop += off - nav.clientHeight / 2;
    };
    nav.addEventListener("toggle", (e) => {
      if (e.newState === "open") reveal();
    });
    // A menu left open would float over the column it becomes.
    matchMedia("(min-width: 901px)").addEventListener("change", () => {
      if (nav.matches(":popover-open")) nav.hidePopover();
    });
    reveal();
  }

  // Search's code and index are fetched when the reader first goes to use it.
  // Failing to get either is reported here, and the next use tries again.
  function initSearch() {
    const box = document.querySelector(".guide-search");
    const input = box.querySelector("input");
    const status = box.querySelector("[role=status]");
    let started = false;
    let failed = false;
    const report = (message) => {
      status.textContent = message;
      box.classList.toggle("open", !!message);
    };
    const start = async () => {
      if (started) return;
      started = true;
      try {
        const module = await import(new URL(box.dataset.module, location.href).href);
        await module.startSearch(box);
        failed = false;
      } catch {
        started = false;
        failed = true;
        if (document.activeElement === input) {
          report(JSON.parse(box.dataset.messages).unavailable);
        }
      }
    };
    input.addEventListener("focus", start);
    input.addEventListener("input", start);
    input.addEventListener("blur", () => {
      if (failed) report("");
    });
    box.hidden = false;
  }

  followAnchor();
  window.addEventListener("hashchange", followAnchor);
  initLanguageMenu();
  initThemeToggle();
  initSidebar();
  initSearch();
})();
