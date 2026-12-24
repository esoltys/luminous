import { describe, expect, it } from "vitest";
import { i18n } from "../../stores/i18n.svelte";
import { SOURCE_KIND_LABEL_KEYS, sourceKindLabel } from "./sourceKindLabel";

describe("sourceKindLabel", () => {
  it("has text for every kind of source, never the raw key", () => {
    for (const key of SOURCE_KIND_LABEL_KEYS) {
      expect(i18n.t(key), key).not.toBe(key);
    }
  });

  it("names a OneDrive source", () => {
    expect(sourceKindLabel("onedrive")).toBe("OneDrive");
  });
});
