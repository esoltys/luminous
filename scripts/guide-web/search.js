// The guide's search: the index's format, how text is matched, and the search
// box. The generator builds each language's index with buildIndex, and the
// reader's browser loads this same file the first time they search.
//
// The index holds readable text, because results quote it. Text and query are
// both normalised here, by `fold`, so the two cannot drift apart.

/**
 * The index of one language: per section, its id, title and parts, each part the
 * anchor, heading and words of a stretch of text (the first has neither anchor
 * nor heading).
 *
 * @typedef {[id: string, title: string, parts: [anchor: string, heading: string, text: string][]][]} Index
 *
 * @typedef {object} Result
 * @property {string} url Below the language's folder.
 * @property {string} section The section's title.
 * @property {string} heading Empty for the section's opening.
 * @property {[before: string, match: string, after: string]} extract
 */

/**
 * @param {readonly {id: string, title: string, parts: readonly {id: string, heading: string, text: string}[]}[]} sections
 * @returns {Index}
 */
export function buildIndex(sections) {
  return sections.map((s) => [s.id, s.title, s.parts.map((p) => [p.id, p.heading, p.text])]);
}

/** Marks that change nothing a reader would search by: Arabic harakat and
    tatweel, the Devanagari nukta, and zero-width joiners. */
const IGNORED = /[\u0610-\u061a\u0640\u064b-\u065f\u0670\u06d6-\u06ed\u093c\u200c-\u200f]/;
const ACCENT = /[\u0300-\u036f]/;
/** Letters with no decomposition, or a common spelling without their mark. */
const SAME = {
  ß: "ss",
  æ: "ae",
  œ: "oe",
  ø: "o",
  ł: "l",
  "\u0671": "\u0627", // alef wasla: alef
  "\u0649": "\u064a", // alef maksura: ya
  "\u06cc": "\u064a", // Persian ya
  "\u0629": "\u0647", // ta marbuta: ha
};

/**
 * `text` without case and the differences above. Accents go from Latin letters
 * and the Russian ё, but stay where they make another letter (й, ї) or a vowel
 * (Devanagari). `at[i]` is where the i-th unit of the result came from.
 */
function fold(text) {
  let out = "";
  /** @type {number[]} */
  const at = [];
  let base = "";
  let from = 0;
  for (const char of text) {
    for (let c of char.normalize("NFKD").toLowerCase()) {
      if (IGNORED.test(c)) continue;
      if (ACCENT.test(c)) {
        if (/\p{Script=Latin}/u.test(base) || (base === "е" && c === "\u0308")) continue;
        // A mark that stays rejoins its letter, or "мои" would begin "мой".
        const joined = (out.slice(-1) + c).normalize("NFC");
        if (joined.length === 1) {
          out = out.slice(0, -1) + joined;
          continue;
        }
      } else {
        base = c;
      }
      // Arabic-Indic digits.
      if (c >= "\u0660" && c <= "\u0669") c = String(c.charCodeAt(0) - 0x660);
      c = SAME[c] ?? c;
      out += c;
      for (let i = 0; i < c.length; i++) at.push(from);
    }
    from += char.length;
  }
  at.push(from);
  return { text: out, at };
}

const WORDS = /[\p{L}\p{M}\p{N}]+/gu;
const WORD_CHAR = /[\p{L}\p{M}\p{N}]/u;
/** Scripts written without spaces between words. */
const UNSPACED = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;
/** The Arabic article, alone or behind a joined preposition or "and". */
const ARTICLES = ["ال", "وال", "بال", "كال", "فال", "لل"];

const startsWord = (text, i) =>
  i === 0 || !WORD_CHAR.test(text[i - 1]) || UNSPACED.test(text[i - 1]);

/** Where a folded term begins a word in folded text, or -1. Chinese has no
    spaces to mark words, so a term in it matches anywhere. */
function find(text, term) {
  for (let i = text.indexOf(term); i !== -1; i = text.indexOf(term, i + 1)) {
    if (UNSPACED.test(term) || startsWord(text, i)) return i;
    if (ARTICLES.some((a) => text.endsWith(a, i) && startsWord(text, i - a.length))) return i;
  }
  return -1;
}

const BEFORE = 30;
const AFTER = 90;

/** A stretch of `text` around the units `start` to `end`, cut between words
    where it can be. */
function extractOf(text, start, end) {
  let from = Math.max(0, start - BEFORE);
  if (from > 0) {
    const space = text.indexOf(" ", from);
    if (space !== -1 && space < start) from = space + 1;
  }
  let to = Math.min(text.length, end + AFTER);
  if (to < text.length) {
    const space = text.lastIndexOf(" ", to);
    if (space > end) to = space;
  }
  // Never between the two halves of a surrogate pair.
  if (/[\udc00-\udfff]/.test(text[from] ?? "")) from--;
  if (/[\udc00-\udfff]/.test(text[to] ?? "")) to++;
  return /** @type {Result["extract"]} */ ([
    (from > 0 ? "…" : "") + text.slice(from, start),
    text.slice(start, end),
    text.slice(end, to) + (to < text.length ? "…" : ""),
  ]);
}

/**
 * Prepares an index for searching. Every word of a query must begin a word in a
 * result's heading, text or section title. Results whose heading has all of the
 * words come first, then those with some, then matches in the text; each group
 * keeps the guide's order.
 *
 * @param {Index} index
 * @returns {(query: string) => Result[]}
 */
export function createSearch(index) {
  const entries = index.flatMap(([id, section, parts]) =>
    parts.map(([anchor, heading, text]) => ({
      url: anchor ? `${id}/#${anchor}` : `${id}/`,
      section,
      heading,
      text,
      title: fold(heading || section).text,
      context: heading ? fold(section).text : "",
      body: fold(text),
    })),
  );
  return (query) => {
    const terms = fold(query).text.match(WORDS) ?? [];
    if (!terms.length) return [];
    const ranked = entries.flatMap((entry) => {
      let inTitle = 0;
      let inBody = 0;
      let first = -1;
      let length = 0;
      for (const term of terms) {
        const title = find(entry.title, term) !== -1;
        const at = find(entry.body.text, term);
        if (!title && at === -1 && find(entry.context, term) === -1) return [];
        if (title) inTitle++;
        if (at !== -1) {
          inBody++;
          if (first === -1 || at < first) [first, length] = [at, term.length];
        }
      }
      // The section's title alone would list every heading under it.
      if (!inTitle && !inBody) return [];
      const rank = inTitle === terms.length ? 0 : inTitle ? 1 : 2;
      return [{ entry, rank, first, length }];
    });
    ranked.sort((a, b) => a.rank - b.rank);
    return ranked.map(({ entry, first, length }) => {
      const { at } = entry.body;
      let [start, end] = first === -1 ? [0, 0] : [at[first], at[first + length]];
      // Never part a letter from its vowel signs or accents.
      while (/\p{M}/u.test(entry.text[end] ?? "")) end++;
      return {
        url: entry.url,
        section: entry.section,
        heading: entry.heading,
        extract: extractOf(entry.text, start, end),
      };
    });
  };
}

const span = (tag, className, ...content) => {
  const el = document.createElement(tag);
  el.className = className;
  el.append(...content);
  return el;
};

/**
 * Makes the page's search box work. It names the language's index and messages
 * in its data attributes; the index is fetched now. site.js imports this by
 * URL, which knip cannot see.
 *
 * @public
 *
 * @param {HTMLElement} root
 */
export function startSearch(root) {
  const input = root.querySelector("input");
  const status = root.querySelector("[role=status]");
  const list = root.querySelector("ul");
  const messages = JSON.parse(root.dataset.messages);
  const plurals = new Intl.PluralRules(document.documentElement.lang);
  // Result links are written from the index, which sits in the language folder.
  const folder = new URL(root.dataset.index, location.href);

  let search = null;
  let loading = false;
  async function load() {
    if (search || loading) return;
    loading = true;
    try {
      const response = await fetch(folder);
      if (!response.ok) throw new Error(response.statusText);
      search = createSearch(await response.json());
      if (root.contains(document.activeElement)) show();
    } catch {
      status.textContent = messages.unavailable;
      root.classList.add("open");
    } finally {
      loading = false;
    }
  }

  const close = () => {
    root.classList.remove("open");
    list.replaceChildren();
    status.textContent = "";
  };

  function show() {
    if (!search) return load();
    if (!input.value.match(WORDS)) return close();
    const results = search(input.value);
    list.replaceChildren(
      ...results.map(({ url, section, heading, extract: [before, match, after] }) => {
        const link = span(
          "a",
          "",
          span("span", "guide-search__title", heading || section),
          heading ? span("span", "guide-search__section", section) : "",
          span("span", "guide-search__extract", before, match && span("mark", "", match), after),
        );
        link.href = new URL(url, folder).href;
        return span("li", "", link);
      }),
    );
    const n = results.length;
    const form = messages.results[plurals.select(n)] ?? messages.results.other;
    status.textContent = n
      ? form.replace("{n}", n.toLocaleString(document.documentElement.lang))
      : messages.noResults;
    root.classList.add("open");
  }

  input.addEventListener("input", show);
  input.addEventListener("focus", show);
  root.addEventListener("keydown", (e) => {
    // Enter and the arrows belong to an input method while it is composing.
    if (e.isComposing) return;
    const links = [...list.querySelectorAll("a")];
    const current = links.indexOf(/** @type {HTMLAnchorElement} */ (document.activeElement));
    if (e.key === "Escape") {
      if (!root.classList.contains("open")) return;
      e.preventDefault();
      input.focus();
      close();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      if (e.target === input && !root.classList.contains("open")) show();
      else if (links.length) {
        const next = current + (e.key === "ArrowDown" ? 1 : -1);
        if (next < 0) input.focus();
        else links[Math.min(next, links.length - 1)].focus();
      }
      e.preventDefault();
    } else if (e.key === "Enter" && e.target === input) {
      e.preventDefault();
      list.querySelector("a")?.click();
    }
  });
  list.addEventListener("click", (e) => {
    if (/** @type {Element} */ (e.target).closest("a")) close();
  });
  root.addEventListener("focusout", (e) => {
    if (e.relatedTarget && !root.contains(/** @type {Node} */ (e.relatedTarget))) close();
  });
  document.addEventListener("pointerdown", (e) => {
    if (!root.contains(/** @type {Node} */ (e.target))) close();
  });

  load();
}
