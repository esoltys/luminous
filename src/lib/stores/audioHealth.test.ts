import { beforeEach, describe, expect, it } from "vitest";
import { audioHealthStore } from "./audioHealth.svelte";

describe("audioHealthStore", () => {
  beforeEach(() => {
    audioHealthStore.reset();
  });

  it("defaults high-severity groups expanded and medium/low collapsed", () => {
    expect(audioHealthStore.isGroupCollapsed("empty_file", "high")).toBe(false);
    expect(audioHealthStore.isGroupCollapsed("suspected_lossy", "medium")).toBe(true);
    expect(audioHealthStore.isGroupCollapsed("checksum_mismatch", "low")).toBe(true);
  });

  it("toggles group collapse state and persists across reloads", () => {
    audioHealthStore.toggleGroup("suspected_lossy", "medium");
    expect(audioHealthStore.isGroupCollapsed("suspected_lossy", "medium")).toBe(false);

    audioHealthStore.toggleGroup("empty_file", "high");
    expect(audioHealthStore.isGroupCollapsed("empty_file", "high")).toBe(true);

    const raw = localStorage.getItem("luminous:audioHealthTable:v1");
    expect(raw).toBeTruthy();
    const parsed = JSON.parse(raw!);
    expect(parsed.collapsedOverrides.suspected_lossy).toBe(false);
    expect(parsed.collapsedOverrides.empty_file).toBe(true);
  });

  it("toggles column visibility and persists width overrides", () => {
    expect(audioHealthStore.visibleColumns.severity).toBe(false);
    audioHealthStore.toggleColumn("severity");
    expect(audioHealthStore.visibleColumns.severity).toBe(true);

    audioHealthStore.setColumnWidth("detail", 240);
    expect(audioHealthStore.columnWidths.detail).toBe(240);

    audioHealthStore.setColumnWidth("detail", 10);
    expect(audioHealthStore.columnWidths.detail).toBe(40);

    audioHealthStore.resetColumnWidth("detail");
    expect(audioHealthStore.columnWidths.detail).toBeUndefined();
  });

  it("toggles sort field and direction", () => {
    expect(audioHealthStore.sortField).toBe("title");
    expect(audioHealthStore.sortAsc).toBe(true);

    audioHealthStore.toggleSort("title");
    expect(audioHealthStore.sortAsc).toBe(false);

    audioHealthStore.toggleSort("filesize");
    expect(audioHealthStore.sortField).toBe("filesize");
    expect(audioHealthStore.sortAsc).toBe(false);
  });
});
