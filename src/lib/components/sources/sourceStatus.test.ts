import { describe, it, expect } from "vitest";
import { folderSourcesStatus, remoteSourcesStatus } from "./sourceStatus";

// Keys echo back, so each assertion names the table row it covers.
const t = (key: string) => key;
const p = (key: string, count: number) => `${key}:${count}`;

describe("folderSourcesStatus", () => {
  it("is off with no folders", () => {
    expect(folderSourcesStatus(t, p, { total: 0, unavailable: 0, scanning: false })).toEqual({
      kind: "off",
      text: "settingsCards.noneAdded",
    });
  });

  it("counts the folders", () => {
    expect(folderSourcesStatus(t, p, { total: 3, unavailable: 0, scanning: false })).toEqual({
      kind: "ok",
      text: "settingsCards.folderCount:3",
    });
  });

  it("asks for attention and counts the unavailable ones", () => {
    expect(folderSourcesStatus(t, p, { total: 3, unavailable: 1, scanning: false })).toEqual({
      kind: "attention",
      text: "settingsCards.folderCount:3, settingsCards.unavailableCount:1",
    });
  });

  it("reads Scanning while a scan runs, even with an unavailable folder", () => {
    expect(folderSourcesStatus(t, p, { total: 3, unavailable: 1, scanning: true })).toEqual({
      kind: "ok",
      text: "sidebar.scanning",
    });
  });
});

describe("remoteSourcesStatus", () => {
  it("is off with no servers", () => {
    expect(remoteSourcesStatus(t, p, { total: 0, unavailable: 0, syncing: false })).toEqual({
      kind: "off",
      text: "settingsCards.noneAdded",
    });
  });

  it("counts the servers", () => {
    expect(remoteSourcesStatus(t, p, { total: 2, unavailable: 0, syncing: false })).toEqual({
      kind: "ok",
      text: "settingsCards.serverCount:2",
    });
  });

  it("asks for attention and counts the unreachable ones", () => {
    expect(remoteSourcesStatus(t, p, { total: 2, unavailable: 2, syncing: false })).toEqual({
      kind: "attention",
      text: "settingsCards.serverCount:2, settingsCards.unreachableCount:2",
    });
  });

  it("reads Syncing while any server syncs", () => {
    expect(remoteSourcesStatus(t, p, { total: 2, unavailable: 0, syncing: true })).toEqual({
      kind: "ok",
      text: "settings.webdavStatusSyncing",
    });
  });
});
