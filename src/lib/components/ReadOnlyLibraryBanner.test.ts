import "@testing-library/jest-dom";
import { describe, it, expect, vi, afterEach } from "vitest";
import { render, screen } from "@testing-library/svelte";
import ReadOnlyLibraryBanner from "./ReadOnlyLibraryBanner.svelte";
import { collectionStore } from "../stores/collection.svelte";
import type { DbAccess } from "../types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn().mockResolvedValue(null) }));

function setAccess(db_access: DbAccess) {
  collectionStore.dbSchemaStatus = { db_version: 130, app_version: 120, db_access };
}

describe("ReadOnlyLibraryBanner.svelte", () => {
  afterEach(() => {
    collectionStore.dbSchemaStatus = null;
  });

  it("explains why edits fail when a newer build made the library read-only", () => {
    setAccess("read_only");
    render(ReadOnlyLibraryBanner);
    expect(screen.getByRole("status")).toHaveTextContent(/Read-only.*Update Luminous/);
  });

  it.each<DbAccess>(["full", "blocked"])("stays out of the way when access is %s", (access) => {
    setAccess(access);
    render(ReadOnlyLibraryBanner);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("stays out of the way before the status has loaded", () => {
    render(ReadOnlyLibraryBanner);
    expect(screen.queryByRole("status")).toBeNull();
  });
});
