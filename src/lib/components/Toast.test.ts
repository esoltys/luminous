import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import Toast from "./Toast.svelte";
import { toastStore } from "../stores/toast.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { i18n } from "../stores/i18n.svelte";
import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

describe("Toast.svelte", () => {
  let writeTextMock: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    vi.useFakeTimers();
    i18n.currentLocale = "en-CA";
    toastStore.preferencesLoaded = true;
    writeTextMock = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, {
      clipboard: {
        writeText: writeTextMock,
      },
    });
    for (const m of [...toastStore.messages]) {
      toastStore.dismiss(m.id);
    }
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("renders an error toast with a copy button and copies text to clipboard on click", async () => {
    toastStore.show("Failed to save tags: write error", "error");

    render(Toast);

    expect(screen.getByText("Failed to save tags: write error")).toBeInTheDocument();

    const copyBtn = screen.queryByLabelText("Copy error to clipboard");
    expect(copyBtn).toBeInTheDocument();
    expect(copyBtn).toHaveAttribute("title", "Copy error to clipboard");

    await fireEvent.click(copyBtn!);

    expect(writeTextMock).toHaveBeenCalledWith("Failed to save tags: write error");

    expect(screen.queryByLabelText("Copied to clipboard")).toBeInTheDocument();

    await vi.advanceTimersByTimeAsync(1500);

    expect(screen.queryByLabelText("Copy error to clipboard")).toBeInTheDocument();
    expect(screen.queryByLabelText("Copied to clipboard")).not.toBeInTheDocument();
  });

  it("does not render a copy button for non-error toasts", () => {
    toastStore.show("Playlist saved", "success");
    toastStore.show("Scanned 50 songs", "info");
    toastStore.show("Playback warning", "warning");
    toastStore.show("Milestone reached!", "milestone");

    render(Toast);

    expect(screen.queryByLabelText("Copy error to clipboard")).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/copy/i)).not.toBeInTheDocument();
  });

  it("shows the icon each celebration asks for, defaulting to the sparkle", () => {
    toastStore.celebrate("Welcome to Luminous!", "star");
    toastStore.celebrate("Luminous has been updated", "sparkle");
    toastStore.show("A milestone with no icon", "milestone");

    render(Toast);

    const icons = [...document.querySelectorAll("[data-milestone-icon]")].map((el) =>
      el.getAttribute("data-milestone-icon"),
    );
    expect(icons).toEqual(["star", "sparkle", "sparkle"]);
  });

  it("dismisses the toast when clicking the dismiss button", async () => {
    const id = toastStore.show("Temporary error", "error");

    render(Toast);

    const dismissBtn = screen.getByLabelText("Dismiss notification");
    expect(dismissBtn).toBeInTheDocument();

    await fireEvent.click(dismissBtn);

    expect(toastStore.messages.find((m) => m.id === id)).toBeUndefined();
  });

  it("renders localized labels in French", async () => {
    await i18n.setLocale("fr-CA");
    toastStore.show("Échec de l'enregistrement", "error");

    render(Toast);

    const copyBtn = screen.queryByLabelText("Copier l'erreur dans le presse-papiers");
    expect(copyBtn).toBeInTheDocument();
    expect(copyBtn).toHaveAttribute("title", "Copier l'erreur dans le presse-papiers");

    const dismissBtn = screen.queryByLabelText("Fermer la notification");
    expect(dismissBtn).toBeInTheDocument();

    await fireEvent.click(copyBtn!);

    expect(screen.queryByLabelText("Copié dans le presse-papiers")).toBeInTheDocument();
  });

  it("renders a toast action button and invokes its callback on click without dismissing the toast", async () => {
    const onClick = vi.fn();
    const id = toastStore.show(
      "Update downloaded — restart to finish installing.",
      "success",
      undefined,
      undefined,
      {
        label: "Restart to Update",
        onClick,
      },
    );

    render(Toast);

    const actionBtn = screen.getByText("Restart to Update");
    expect(actionBtn).toBeInTheDocument();

    await fireEvent.click(actionBtn);

    expect(onClick).toHaveBeenCalledTimes(1);
    expect(toastStore.messages.find((m) => m.id === id)).toBeDefined();
  });

  it("renders a task progress notification, updates in place, and completes without line-through on task name", async () => {
    toastStore.startTask({
      taskId: "album-save",
      taskName: "Saving tags for Nevermind",
      text: "Saving tags for Nevermind (5/15)...",
      total: 15,
      current: 5,
    });

    render(Toast);

    expect(screen.getByText("Saving tags for Nevermind (5/15)...")).toBeInTheDocument();
    expect(screen.getByText("5 / 15")).toBeInTheDocument();

    // Update in place
    toastStore.updateTask("album-save", {
      text: "Saving tags for Nevermind (10/15)...",
      current: 10,
    });
    await tick();
    expect(screen.getByText("Saving tags for Nevermind (10/15)...")).toBeInTheDocument();
    expect(screen.getByText("10 / 15")).toBeInTheDocument();

    // Complete task (e.g. even if caller passes "Done")
    toastStore.completeTask("album-save", "Done");
    await tick();
    const completedLabel = screen.getByText("Saving tags for Nevermind");
    expect(completedLabel).toBeInTheDocument();
    expect(completedLabel.className).not.toContain("line-through");
    expect(screen.queryByText("Done")).not.toBeInTheDocument();
    expect(screen.queryByText("10 / 15")).not.toBeInTheDocument();
  });

  it("displays explicit completedText when provided on completeTask", async () => {
    toastStore.startTask({
      taskId: "provenance-verify",
      text: "Verifying audio authenticity for 13 tracks...",
      total: 13,
      current: 0,
    });

    render(Toast);
    expect(screen.getByText("Verifying audio authenticity for 13 tracks...")).toBeInTheDocument();

    toastStore.completeTask(
      "provenance-verify",
      "Audio authenticity verification complete for 13 tracks",
      4000,
    );
    await tick();

    expect(
      screen.getByText("Audio authenticity verification complete for 13 tracks"),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Verifying audio authenticity for 13 tracks..."),
    ).not.toBeInTheDocument();
  });

  describe("notification options menu", () => {
    beforeEach(() => {
      toastStore.preferences = {};
    });

    async function openMenu() {
      await fireEvent.click(screen.getByRole("button", { name: "Notification options" }));
      await tick();
    }

    it("paints nothing until saved preferences are applied, then only what they allow", async () => {
      toastStore.preferencesLoaded = false;
      toastStore.channel("library").show("3 songs added", "success");
      toastStore.show("Added to Queue");
      render(Toast);
      expect(screen.queryByText("3 songs added")).toBeNull();
      expect(screen.queryByText("Added to Queue")).toBeNull();

      vi.mocked(invoke).mockResolvedValueOnce({
        notification_preferences: JSON.stringify({ library: "off" }),
      });
      await toastStore.loadPreferences();
      await tick();

      expect(screen.queryByText("3 songs added")).toBeNull();
      expect(screen.getByText("Added to Queue")).toBeInTheDocument();
    });

    it("is not offered on errors or warnings", () => {
      toastStore.show("Sync failed", "error");
      toastStore.show("Duplicates found", "warning");
      render(Toast);
      expect(screen.queryByRole("button", { name: "Notification options" })).toBeNull();
    });

    it("turns off the toast's type and replaces it with an Undo notice", async () => {
      toastStore.channel("devices").show("Synced Walkman", "success");
      render(Toast);
      await openMenu();

      await fireEvent.click(
        screen.getByRole("menuitem", { name: "Turn off all notifications for Devices and sync" }),
      );
      await tick();

      expect(toastStore.preferenceFor("devices")).toBe("off");
      // The removed toast may still be fading out of the DOM, so check what's on screen in the store.
      expect(toastStore.messages.map((m) => m.text)).toEqual([
        "Notifications for Devices and sync turned off",
      ]);
      expect(screen.getByText("Notifications for Devices and sync turned off")).toBeInTheDocument();
      await fireEvent.click(screen.getByRole("button", { name: "Undo" }));
      expect(toastStore.preferenceFor("devices")).toBe("default");
    });

    it("offers low priority on a toast that stays, and high priority on one that auto-dismisses", async () => {
      toastStore.show("Added to Queue");
      render(Toast);
      await openMenu();

      expect(
        screen.queryByRole("menuitem", { name: "Make Action confirmations high priority" }),
      ).toBeNull();
      await fireEvent.click(
        screen.getByRole("menuitem", { name: "Make Action confirmations low priority" }),
      );
      await tick();
      expect(toastStore.preferenceFor("confirmations")).toBe("low");

      await openMenu();
      await fireEvent.click(
        screen.getByRole("menuitem", { name: "Make Action confirmations high priority" }),
      );
      expect(toastStore.preferenceFor("confirmations")).toBe("high");
    });

    it("opens notification settings in Settings > General", async () => {
      toastStore.show("Added to Queue");
      render(Toast);
      await openMenu();

      await fireEvent.click(screen.getByRole("menuitem", { name: "Notification settings" }));

      expect(navigationStore.activeTab).toBe("settings");
      expect(navigationStore.settingsSubTab).toBe("general");
    });
  });

  it("says how many grouped notifications a toast stands for", async () => {
    toastStore.batchWaits = { devices: 10 };
    const devices = toastStore.channel("devices");
    devices.show("Walkman connected", "success");
    devices.show("Walkman synced", "success");
    devices.show("Walkman ejected", "success");

    render(Toast);
    await tick();

    expect(screen.getByText("Walkman ejected")).toBeInTheDocument();
    expect(screen.getByText("+2 more")).toBeInTheDocument();
    toastStore.batchWaits = {};
  });

  it("offsets header toasts beside the AppLogo from the sm breakpoint upward (#2588)", () => {
    toastStore.show("Saved");
    render(Toast);
    const toastEl = screen.getByText("Saved").closest(".fixed");
    expect(toastEl).toBeTruthy();
    expect(toastEl).toHaveClass("end-0", "sm:end-22");
    expect(toastEl).not.toHaveClass("lg:end-22");
  });
});
