import { render, waitFor } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";
import LibraryBadge from "./LibraryBadge.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => "/home/emma/Music"),
}));

describe("LibraryBadge in a Flatpak", () => {
  it("updates its tooltip to the host location of a portal folder", async () => {
    const path = "/run/user/1000/doc/a1b2/Music";
    const { container } = render(LibraryBadge, {
      directory: { path, color: null, nickname: null },
    });

    await waitFor(() => expect(container.innerHTML).toContain("/home/emma/Music"));
    expect(container.innerHTML).not.toContain(path);
  });
});
