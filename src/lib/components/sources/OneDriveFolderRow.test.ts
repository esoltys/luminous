import { describe, it, expect, beforeEach } from "vitest";
import { render, screen } from "@testing-library/svelte";
import OneDriveFolderRow from "./OneDriveFolderRow.svelte";
import { onedriveStore } from "../../stores/onedrive.svelte";

const folder = {
  id: 1,
  driveId: "d",
  itemId: "i",
  name: "Music",
  path: "/Music",
  nickname: null,
  icon: null,
  color: null,
  lastSyncedAt: null,
  songCount: 3,
};

describe("OneDriveFolderRow", () => {
  beforeEach(() => {
    onedriveStore.statusKnown = true;
  });

  it("asks for a sign-in and disables scanning while signed out", () => {
    onedriveStore.signedIn = false;
    render(OneDriveFolderRow, { folder });

    expect(screen.getByText(/Sign in with Microsoft first/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Sign in" })).toBeTruthy();
    expect(screen.getByRole("button", { name: /scan/i }).hasAttribute("disabled")).toBe(true);
  });

  it("says nothing about signing in while signed in", () => {
    onedriveStore.signedIn = true;
    render(OneDriveFolderRow, { folder });

    expect(screen.queryByText(/Sign in with Microsoft first/)).toBeNull();
    expect(screen.getByRole("button", { name: /scan/i }).hasAttribute("disabled")).toBe(false);
  });
});
