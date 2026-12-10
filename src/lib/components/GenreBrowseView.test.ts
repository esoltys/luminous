import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, within } from "@testing-library/svelte";

const mockInvoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import GenreBrowseView from "./GenreBrowseView.svelte";
import { tagsStore } from "../stores/tags.svelte";

describe("GenreBrowseView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockResolvedValue([]);
    tagsStore.allTags = [{ name: "Rock", song_count: 12 }];
    tagsStore.noGenreCount = 0;
    tagsStore.artistTags = [{ name: "Grammy Award", song_count: 5 }];
    tagsStore.artistHierarchy = [
      { name: "Grammy Award", song_count: 5, color_index: 0, children: [] },
    ];
    tagsStore.artistTagDuplicates = [];
    tagsStore.languages = [];
    tagsStore.hierarchy = [{ name: "Rock", song_count: 12, color_index: 0, children: [] }];
  });

  it("places New Group and Manage Aliases in the header toolbar row and omits the Manage Aliases icon", () => {
    const { container } = render(GenreBrowseView);
    const header = container.querySelector("header")!;
    const rows = Array.from(header.children);
    expect(rows).toHaveLength(2);

    const [topRow, toolbarRow] = rows as [HTMLElement, HTMLElement];

    // Heading, view mode toggle, and sort dropdown stay in the top actions row.
    expect(within(topRow).getByRole("heading", { level: 1, name: "Genres" })).toBeInTheDocument();
    expect(topRow.querySelector("select")).not.toBeNull();
    expect(within(topRow).queryByRole("button", { name: "New group…" })).toBeNull();
    expect(within(topRow).queryByRole("button", { name: "Manage aliases…" })).toBeNull();

    // New Group and Manage Aliases live in the secondary toolbar row beneath title & subtitle.
    const newGroupBtn = within(toolbarRow).getByRole("button", { name: "New group…" });
    const manageAliasesBtn = within(toolbarRow).getByRole("button", { name: "Manage aliases…" });
    expect(newGroupBtn.querySelector("svg")).not.toBeNull();
    expect(manageAliasesBtn.querySelector("svg")).toBeNull();
  });

  it("omits New Group from the toolbar when there are no artist tags", () => {
    tagsStore.artistTags = [];
    tagsStore.artistHierarchy = [];

    const { container } = render(GenreBrowseView);
    const header = container.querySelector("header")!;
    const toolbarRow = header.children[1] as HTMLElement;

    expect(within(toolbarRow).queryByRole("button", { name: "New group…" })).toBeNull();
    const manageAliasesBtn = within(toolbarRow).getByRole("button", { name: "Manage aliases…" });
    expect(manageAliasesBtn.querySelector("svg")).toBeNull();
  });
});
