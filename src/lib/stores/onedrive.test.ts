import { describe, it, expect, beforeEach, vi } from "vitest";

const eventHandlers = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, cb: (event: { payload: unknown }) => void) => {
    eventHandlers.set(event, cb);
    return () => eventHandlers.delete(event);
  }),
}));

vi.mock("@tauri-apps/plugin-process", () => ({
  relaunch: vi.fn(),
}));

import { onedriveStore } from "./onedrive.svelte";
import { navigationStore } from "./navigation.svelte";
import { toastStore } from "./toast.svelte";

describe("onedriveStore session expiry", () => {
  beforeEach(async () => {
    onedriveStore.destroy();
    eventHandlers.clear();
    toastStore.preferencesLoaded = true;
    for (const msg of [...toastStore.messages]) {
      toastStore.dismiss(msg.id);
    }
    onedriveStore.error = null;
    onedriveStore.syncError = null;
    onedriveStore.panelOpenRequested = false;
    await onedriveStore.init();
  });

  it("shows a deeplink toast when onedrive-auth-expired fires and opens the OneDrive modal on click", () => {
    const openSettingsSpy = vi.spyOn(navigationStore, "openSettings");
    const handler = eventHandlers.get("onedrive-auth-expired");
    expect(handler).toBeDefined();

    handler!({ payload: null });
    // Duplicate event does not stack another toast.
    handler!({ payload: null });

    expect(toastStore.messages).toHaveLength(1);
    const toast = toastStore.messages[0];
    expect(toast.variant).toBe("warning");
    expect(toast.text).toContain("session expired");
    expect(toast.action?.label).toBe("Sign in…");

    toast.action!.onClick();
    expect(toastStore.messages).toHaveLength(0);
    expect(onedriveStore.panelOpenRequested).toBe(true);
    expect(openSettingsSpy).toHaveBeenCalledWith("integrations");
    openSettingsSpy.mockRestore();
  });

  it("attaches the Sign in action to a failed onedrive-sync task when auth expires", () => {
    const syncHandler = eventHandlers.get("onedrive-sync-updated");
    const authHandler = eventHandlers.get("onedrive-auth-expired");
    expect(syncHandler).toBeDefined();
    expect(authHandler).toBeDefined();

    // Sync starts (announced)
    syncHandler!({
      payload: {
        enabled: true,
        syncing: true,
        showNotification: true,
        paidSyncActive: false,
        lastSyncAtEpoch: null,
        lastError: null,
        pendingOpsCount: 0,
        remoteBytesUsed: 0,
      },
    });
    // Auth expires while sync is running — does not emit a second toast
    authHandler!({ payload: null });
    expect(toastStore.messages.filter((m) => !m.task)).toHaveLength(0);

    // Sync finishes with session expired error
    syncHandler!({
      payload: {
        enabled: true,
        syncing: false,
        showNotification: true,
        paidSyncActive: false,
        lastSyncAtEpoch: null,
        lastError: "Your Microsoft session expired. Please sign in again.",
        pendingOpsCount: 0,
        remoteBytesUsed: 0,
      },
    });

    const taskToast = toastStore.messages.find((m) => m.task?.taskId === "onedrive-sync");
    expect(taskToast?.task?.status).toBe("failed");
    expect(taskToast?.action?.label).toBe("Sign in…");
  });

  it("clears stale errors and dismisses the auth-expired toast on sign-in", () => {
    const stateHandler = eventHandlers.get("onedrive-state-changed");
    const authHandler = eventHandlers.get("onedrive-auth-expired");
    expect(stateHandler).toBeDefined();
    expect(authHandler).toBeDefined();

    onedriveStore.error = "Old account error";
    onedriveStore.syncError = "Old sync error";
    authHandler!({ payload: null });
    expect(toastStore.messages).toHaveLength(1);

    stateHandler!({
      payload: {
        signedIn: true,
        displayName: "Test User",
        email: "user@example.com",
        grantedScopes: ["User.Read"],
        clientConfigured: true,
      },
    });

    expect(onedriveStore.signedIn).toBe(true);
    expect(onedriveStore.error).toBeNull();
    expect(onedriveStore.syncError).toBeNull();
    expect(toastStore.messages).toHaveLength(0);
  });

  it("does not show a task toast for quiet scheduled syncs", () => {
    const syncHandler = eventHandlers.get("onedrive-sync-updated");
    expect(syncHandler).toBeDefined();

    syncHandler!({
      payload: {
        enabled: true,
        syncing: true,
        showNotification: false,
        paidSyncActive: false,
        lastSyncAtEpoch: null,
        lastError: null,
        pendingOpsCount: 2,
        remoteBytesUsed: 100,
      },
    });
    expect(onedriveStore.syncing).toBe(true);
    expect(toastStore.messages.find((m) => m.task?.taskId === "onedrive-sync")).toBeUndefined();

    syncHandler!({
      payload: {
        enabled: true,
        syncing: false,
        showNotification: false,
        paidSyncActive: false,
        lastSyncAtEpoch: 123,
        lastError: null,
        pendingOpsCount: 0,
        remoteBytesUsed: 100,
      },
    });
    expect(onedriveStore.syncing).toBe(false);
    expect(toastStore.messages).toHaveLength(0);
  });

  it("shows the task toast when a quiet sync promotes mid-cycle", () => {
    const syncHandler = eventHandlers.get("onedrive-sync-updated");
    expect(syncHandler).toBeDefined();

    syncHandler!({
      payload: {
        enabled: true,
        syncing: true,
        showNotification: false,
        paidSyncActive: false,
        lastSyncAtEpoch: null,
        lastError: null,
        pendingOpsCount: 0,
        remoteBytesUsed: 0,
      },
    });
    expect(toastStore.messages.find((m) => m.task?.taskId === "onedrive-sync")).toBeUndefined();

    syncHandler!({
      payload: {
        enabled: true,
        syncing: true,
        showNotification: true,
        paidSyncActive: false,
        lastSyncAtEpoch: null,
        lastError: null,
        pendingOpsCount: 60,
        remoteBytesUsed: 0,
      },
    });
    expect(toastStore.messages.find((m) => m.task?.taskId === "onedrive-sync")?.task?.status).toBe(
      "running",
    );

    syncHandler!({
      payload: {
        enabled: true,
        syncing: false,
        showNotification: true,
        paidSyncActive: false,
        lastSyncAtEpoch: 456,
        lastError: null,
        pendingOpsCount: 0,
        remoteBytesUsed: 0,
      },
    });
    expect(toastStore.messages.find((m) => m.task?.taskId === "onedrive-sync")?.task?.status).toBe(
      "done",
    );
  });

  it("still shows the Sign in toast when auth expires during a quiet sync", () => {
    const syncHandler = eventHandlers.get("onedrive-sync-updated");
    const authHandler = eventHandlers.get("onedrive-auth-expired");
    expect(syncHandler).toBeDefined();
    expect(authHandler).toBeDefined();

    syncHandler!({
      payload: {
        enabled: true,
        syncing: true,
        showNotification: false,
        paidSyncActive: false,
        lastSyncAtEpoch: null,
        lastError: null,
        pendingOpsCount: 0,
        remoteBytesUsed: 0,
      },
    });
    authHandler!({ payload: null });

    expect(toastStore.messages).toHaveLength(1);
    expect(toastStore.messages[0].variant).toBe("warning");
    expect(toastStore.messages[0].action?.label).toBe("Sign in…");
  });
});
