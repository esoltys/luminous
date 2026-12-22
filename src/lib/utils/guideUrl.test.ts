import { describe, expect, it } from "vitest";
import { MANUAL_LANGUAGES } from "../locales/index";
import { GUIDE_SECTIONS, guideUrl } from "./guideUrl";

const guides = import.meta.glob("/docs/user-guide/luminous-user-guide-*.html", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

describe("guideUrl", () => {
  it("points at the guide in the reader's language, and at a section by its id", () => {
    expect(guideUrl("DE")).toBe("https://esoltys.dev/luminous/guide/de/");
    expect(guideUrl("PT", "metadata-enrichment")).toBe(
      "https://esoltys.dev/luminous/guide/pt/#metadata-enrichment",
    );
  });

  it("only links to sections that every guide has", () => {
    for (const code of MANUAL_LANGUAGES) {
      const html = guides[`/docs/user-guide/luminous-user-guide-${code}.html`];
      for (const section of Object.values(GUIDE_SECTIONS)) {
        expect(html, `${code} has no #${section}`).toContain(`id="${section}"`);
      }
    }
  });
});
