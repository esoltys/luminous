import { afterEach, describe, expect, it } from "vitest";
import { resolveArtUrl, setRemoteArtGate } from "./index";

describe("resolveArtUrl while Offline", () => {
  afterEach(() => setRemoteArtGate(() => true));

  it("drops remote artwork and keeps cached art", () => {
    setRemoteArtGate(() => false);
    expect(resolveArtUrl("https://station.example/favicon.ico")).toBeNull();
    expect(resolveArtUrl("album-1.jpg")).not.toBeNull();
  });

  it("returns remote artwork while Online", () => {
    expect(resolveArtUrl("https://station.example/favicon.ico")).toBe(
      "https://station.example/favicon.ico",
    );
  });
});
