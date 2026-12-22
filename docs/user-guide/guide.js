// Luminous user guide: the screenshot lightbox. The guide is published as
// website pages (scripts/guide-web/), which add the header, sidebar and search.
(function () {
  "use strict";

  const root = document.documentElement;

  const LABELS_BY_LANG = {
    en: { fit: "Fit to screen", actual: "Actual size (1:1)", close: "Close (Esc)" },
    fr: { fit: "Ajuster à l’écran", actual: "Taille réelle (1:1)", close: "Fermer (Échap)" },
    de: { fit: "An Bildschirm anpassen", actual: "Originalgröße (1:1)", close: "Schließen (Esc)" },
    es: { fit: "Ajustar a la pantalla", actual: "Tamaño real (1:1)", close: "Cerrar (Esc)" },
    it: { fit: "Adatta allo schermo", actual: "Dimensioni reali (1:1)", close: "Chiudi (Esc)" },
    ru: { fit: "По размеру экрана", actual: "Реальный размер (1:1)", close: "Закрыть (Esc)" },
    uk: { fit: "За розміром екрана", actual: "Справжній розмір (1:1)", close: "Закрити (Esc)" },
    pt: { fit: "Ajustar à tela", actual: "Tamanho real (1:1)", close: "Fechar (Esc)" },
    hi: { fit: "स्क्रीन के अनुसार फ़िट करें", actual: "वास्तविक आकार (1:1)", close: "बंद करें (Esc)" },
    zh: { fit: "适应屏幕", actual: "实际大小 (1:1)", close: "关闭 (Esc)" },
    ar: { fit: "ملاءمة للشاشة", actual: "الحجم الفعلي (1:1)", close: "إغلاق (Esc)" },
  };
  const baseLang = (root.lang || "").toLowerCase().split("-")[0];
  const LABELS = LABELS_BY_LANG[root.lang] || LABELS_BY_LANG[baseLang] || LABELS_BY_LANG.en;

  // ── Lightbox ──

  const ICON = {
    zoom: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/><line x1="11" y1="8" x2="11" y2="14"/><line x1="8" y1="11" x2="14" y2="11"/></svg>',
    fit: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>',
    actual: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>',
    close: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>',
  };

  let lightbox = null;

  function buildLightbox() {
    const overlay = document.createElement("div");
    overlay.className = "lb-overlay";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.innerHTML =
      '<div class="lb-backdrop"></div>' +
      '<div class="lb-modal">' +
      '<div class="lb-bar"><div class="lb-title"></div><div class="lb-controls">' +
      '<button type="button" class="lb-btn lb-zoom"></button>' +
      `<button type="button" class="lb-btn lb-close" title="${LABELS.close}" aria-label="${LABELS.close}">${ICON.close}</button>` +
      "</div></div>" +
      '<div class="lb-stage"><img class="lb-img" alt=""></div>' +
      "</div>";

    const img = overlay.querySelector(".lb-img");
    const zoomBtn = overlay.querySelector(".lb-zoom");
    const setZoom = (zoomed) => {
      img.classList.toggle("lb-zoomed", zoomed);
      const label = zoomed ? LABELS.fit : LABELS.actual;
      zoomBtn.title = label;
      zoomBtn.setAttribute("aria-label", label);
      zoomBtn.innerHTML = zoomed ? ICON.fit : ICON.actual;
    };

    overlay.querySelector(".lb-backdrop").addEventListener("click", closeLightbox);
    overlay.querySelector(".lb-close").addEventListener("click", closeLightbox);
    overlay.querySelector(".lb-stage").addEventListener("click", (e) => {
      if (e.target === img) setZoom(!img.classList.contains("lb-zoomed"));
      else closeLightbox();
    });
    zoomBtn.addEventListener("click", () => setZoom(!img.classList.contains("lb-zoomed")));

    return { overlay, img, title: overlay.querySelector(".lb-title"), setZoom, opener: null };
  }

  function openLightbox(source) {
    lightbox = lightbox || buildLightbox();
    const lb = lightbox;
    lb.opener = source;
    lb.img.src = source.currentSrc || source.src;
    lb.img.alt = source.alt;
    lb.title.textContent = source.alt;
    lb.overlay.setAttribute("aria-label", source.alt);
    lb.setZoom(false);
    document.body.appendChild(lb.overlay);
    document.body.style.overflow = "hidden";
    void lb.overlay.offsetWidth; // commit the closed state so the fade-in transitions
    lb.overlay.classList.add("open");
    lb.overlay.querySelector(".lb-close").focus();
    document.addEventListener("keydown", onKey);
  }

  function closeLightbox() {
    const lb = lightbox;
    if (!lb || !lb.overlay.isConnected) return;
    document.removeEventListener("keydown", onKey);
    lb.overlay.classList.remove("open");
    document.body.style.overflow = "";
    const done = () => lb.overlay.remove();
    const ms = parseFloat(getComputedStyle(lb.overlay).transitionDuration) * 1000;
    if (ms > 0) setTimeout(done, ms); else done();
    if (lb.opener) lb.opener.focus({ preventScroll: true });
  }

  function onKey(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeLightbox();
    }
  }

  function initLightbox() {
    for (const img of document.querySelectorAll(".shot img")) {
      img.tabIndex = 0;
      img.setAttribute("role", "button");
      const hint = document.createElement("span");
      hint.className = "zoom-hint";
      hint.setAttribute("aria-hidden", "true");
      hint.innerHTML = ICON.zoom;
      img.parentElement.appendChild(hint);
      img.addEventListener("click", () => openLightbox(img));
      img.addEventListener("keydown", (e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          openLightbox(img);
        }
      });
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initLightbox);
  } else {
    initLightbox();
  }
})();
