import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/svelte";
import BackgroundTasksCard from "./BackgroundTasksCard.svelte";
import { prefs } from "../stores/prefs.svelte";
import { syncKeyHashStore } from "../stores/syncKeyHash.svelte";

const task = (overrides: Record<string, unknown> = {}) => ({
  id: "sync-key",
  label: "Background sync key hashing",
  remaining: 11,
  total: 4156,
  linkLabel: "Scanning settings",
  onNavigate: () => {},
  ...overrides,
});

describe("BackgroundTasksCard.svelte", () => {
  it("rounds the percentage down, so work left never shows 100%", () => {
    render(BackgroundTasksCard, { tasks: [task()] });

    expect(screen.getByText(/4,145 \/ 4,156 \(99%\)/)).toBeInTheDocument();
    expect(screen.queryByText(/100%/)).not.toBeInTheDocument();
  });

  it("says how many songs could not be read once nothing remains", () => {
    render(BackgroundTasksCard, { tasks: [task({ remaining: 0, unreadable: 11 })] });

    expect(screen.getByText(/11 songs couldn’t be read/)).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  });

  it("keeps the progress bar and adds the unreadable note while work remains", () => {
    render(BackgroundTasksCard, { tasks: [task({ remaining: 5, unreadable: 1 })] });

    expect(screen.getByRole("progressbar")).toBeInTheDocument();
    expect(screen.getByText(/1 song couldn’t be read/)).toBeInTheDocument();
  });

  it("explains why sync key hashing is running in the store-driven row", () => {
    const prevEnabled = prefs.backgroundSyncKeyHashing;
    const prevRemaining = syncKeyHashStore.remaining;
    const prevTotal = syncKeyHashStore.total;
    prefs.backgroundSyncKeyHashing = true;
    syncKeyHashStore.remaining = 5;
    syncKeyHashStore.total = 10;
    try {
      render(BackgroundTasksCard);
      expect(
        screen.getByText(/Matches songs across PCs to apply synced ratings/),
      ).toBeInTheDocument();
    } finally {
      prefs.backgroundSyncKeyHashing = prevEnabled;
      syncKeyHashStore.remaining = prevRemaining;
      syncKeyHashStore.total = prevTotal;
    }
  });
});
