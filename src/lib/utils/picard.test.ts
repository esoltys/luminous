import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";
import { picardStore } from "../stores/picard.svelte";
import { openInPicard, picardDisabledTooltip } from "./picard";

vi.mock("../stores/toast.svelte", () => ({
  toastStore: { show: vi.fn(), error: vi.fn() },
}));

describe("picardDisabledTooltip", () => {
  beforeEach(() => {
    picardStore.path = "/usr/bin/picard";
  });

  it("returns the not-found tooltip when Picard is unavailable", () => {
    picardStore.path = null;
    expect(picardDisabledTooltip(false)).toBe(i18n.t("picard.notFoundTooltip"));
  });

  it("prefers the not-found tooltip over the remote-only tooltip when Picard is unavailable", () => {
    picardStore.path = null;
    expect(picardDisabledTooltip(true)).toBe(i18n.t("picard.notFoundTooltip"));
  });

  it("returns the remote-not-supported tooltip when Picard is available and all tracks are remote", () => {
    expect(picardDisabledTooltip(true)).toBe(i18n.t("picard.remoteNotSupportedTooltip"));
  });

  it("returns undefined when Picard is available and at least one track is local", () => {
    expect(picardDisabledTooltip(false)).toBeUndefined();
  });
});

describe("openInPicard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("invokes open_in_picard with the given song ids", async () => {
    (invoke as any).mockResolvedValue(undefined);
    await openInPicard([1, 2, 3]);
    expect(invoke).toHaveBeenCalledWith("open_in_picard", { songIds: [1, 2, 3] });
    expect(toastStore.show).not.toHaveBeenCalled();
  });

  it("does nothing for an empty selection", async () => {
    await openInPicard([]);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("surfaces a launch failure (e.g. Picard not found) as an error toast", async () => {
    (invoke as any).mockRejectedValue('{"code":"picardNotFound"}');
    await openInPicard([1]);
    expect(toastStore.error).toHaveBeenCalledWith(
      expect.stringContaining("MusicBrainz Picard wasn't found."),
      undefined,
      undefined,
    );
  });
});
