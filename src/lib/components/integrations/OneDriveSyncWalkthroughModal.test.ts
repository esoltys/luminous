import { fireEvent, render, screen } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SyncSetupSummary } from "../../stores/onedrive.svelte";
import OneDriveSyncWalkthroughModal from "./OneDriveSyncWalkthroughModal.svelte";

const { invokeMock, listenMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(async () => null),
  listenMock: vi.fn(async () => () => {}),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: listenMock,
}));

const sampleSummary: SyncSetupSummary = {
  hasOtherDeviceData: true,
  playlistsCount: 12,
  stationsCount: 5,
  pinsCount: 3,
  suggestedFolders: [
    {
      sourceKey: "local:1",
      path: "D:\\Music",
      originDeviceName: "Desktop",
      nickname: "Main Library",
      icon: null,
      color: null,
    },
  ],
  serversNeedingPassword: [
    {
      id: 7,
      kind: "webdav",
      name: "Home NAS",
      url: "https://nas.local",
      username: "eric",
    },
  ],
  waitingSongsCount: 42,
  walkthroughDismissed: false,
};

describe("OneDriveSyncWalkthroughModal", () => {
  beforeEach(() => {
    invokeMock.mockClear();
    listenMock.mockClear();
  });

  it("shows synced summary counts on step 1 and advances through all 3 steps", async () => {
    const onClose = vi.fn();
    render(OneDriveSyncWalkthroughModal, {
      onClose,
      summaryOverride: sampleSummary,
      initialStep: 0,
    });

    const counts = screen.getByTestId("walkthrough-summary-counts");
    expect(counts.textContent).toContain("12");
    expect(counts.textContent).toContain("5");
    expect(counts.textContent).toContain("3");

    await fireEvent.click(screen.getByRole("button", { name: "Next" }));

    expect(screen.getByTestId("walkthrough-suggested-folder").textContent).toContain(
      "Main Library",
    );
    expect(screen.getByTestId("walkthrough-server-password").textContent).toContain("Home NAS");

    await fireEvent.click(screen.getByRole("button", { name: "Next" }));

    expect(screen.getByText(/42/)).toBeTruthy();

    await fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("calls onClose when skipped from step 1", async () => {
    const onClose = vi.fn();
    render(OneDriveSyncWalkthroughModal, {
      onClose,
      summaryOverride: sampleSummary,
      initialStep: 0,
    });

    await fireEvent.click(screen.getByRole("button", { name: "Skip for now" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("dismisses a suggested folder via IPC", async () => {
    render(OneDriveSyncWalkthroughModal, {
      onClose: vi.fn(),
      summaryOverride: sampleSummary,
      initialStep: 1,
    });

    await fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(invokeMock).toHaveBeenCalledWith("sync_dismiss_suggested_folder", {
      sourceKey: "local:1",
    });
  });
});
