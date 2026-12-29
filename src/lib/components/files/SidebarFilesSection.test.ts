import "@testing-library/jest-dom";
import { describe, it, expect, beforeEach } from "vitest";
import { render, screen } from "@testing-library/svelte";
import SidebarFilesSection from "./SidebarFilesSection.svelte";
import { collectionStore } from "../../stores/collection.svelte";
import { filesStore } from "../../stores/files.svelte";
import { onedriveStore } from "../../stores/onedrive.svelte";

describe("SidebarFilesSection.svelte - attention icon", () => {
  beforeEach(() => {
    collectionStore.webdavServers = [];
    collectionStore.subsonicServers = [];
    onedriveStore.signedIn = true;
    filesStore.loaded = true;
    filesStore.sources = [];
  });

  it("shows the attention icon when a WebDAV server needs a password", () => {
    collectionStore.webdavServers = [{ id: 1, needsPassword: true } as never];
    filesStore.sources = [
      { source: { kind: "webdav", id: 1 }, name: "Files.fm", songCount: 0, available: true },
    ];
    render(SidebarFilesSection, { props: { collapsed: false, showSubItems: true } });

    const btn = screen.getByRole("button", { name: "Files.fm" });
    expect(btn.querySelector('[data-testid="source-attention-icon"]')).toBeInTheDocument();
  });

  it("shows the attention icon when a source is unavailable", () => {
    filesStore.sources = [
      { source: { kind: "folder", id: 2 }, name: "External", songCount: 0, available: false },
    ];
    render(SidebarFilesSection, { props: { collapsed: false, showSubItems: true } });

    const btn = screen.getByRole("button", { name: "External" });
    expect(btn.querySelector('[data-testid="source-attention-icon"]')).toBeInTheDocument();
  });

  it("keeps the regular icon when a source is healthy", () => {
    collectionStore.webdavServers = [{ id: 1, needsPassword: false } as never];
    filesStore.sources = [
      { source: { kind: "webdav", id: 1 }, name: "BandCamp", songCount: 5, available: true },
    ];
    render(SidebarFilesSection, { props: { collapsed: false, showSubItems: true } });

    const btn = screen.getByRole("button", { name: "BandCamp" });
    expect(btn.querySelector('[data-testid="source-attention-icon"]')).not.toBeInTheDocument();
  });
});
