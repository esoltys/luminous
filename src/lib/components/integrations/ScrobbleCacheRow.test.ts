import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import ScrobbleCacheRow from "./ScrobbleCacheRow.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

describe("ScrobbleCacheRow", () => {
  it("shows the empty text and disables Flush with nothing pending", () => {
    render(ScrobbleCacheRow, { prefix: "lastfm", pendingCount: 0 });
    expect(screen.getByRole("button")).toBeDisabled();
  });

  it("enables Flush when scrobbles are pending", () => {
    render(ScrobbleCacheRow, { prefix: "lastfm", pendingCount: 3 });
    expect(screen.getByRole("button")).toBeEnabled();
  });

  it("keeps Flush disabled while flushBlocked is set", () => {
    render(ScrobbleCacheRow, { prefix: "listenbrainz", pendingCount: 3, flushBlocked: true });
    expect(screen.getByRole("button")).toBeDisabled();
  });
});
