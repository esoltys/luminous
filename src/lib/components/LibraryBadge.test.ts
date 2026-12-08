import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import LibraryBadge from "./LibraryBadge.svelte";
import type { MusicDirectory } from "../types";

describe("LibraryBadge.svelte", () => {
  const baseDirectory: MusicDirectory = {
    id: 1,
    path: "C:\\Music\\HighRes",
    is_available: true,
    nickname: null,
    icon: null,
    color: null,
  };

  it("renders folder name extracted from path by default", () => {
    const { getByText } = render(LibraryBadge, {
      props: { directory: baseDirectory },
    });
    expect(getByText("HighRes")).toBeInTheDocument();
  });

  it("renders custom nickname when specified", () => {
    const customDir: MusicDirectory = {
      ...baseDirectory,
      nickname: "Studio FLACs",
    };
    const { getByText } = render(LibraryBadge, {
      props: { directory: customDir },
    });
    expect(getByText("Studio FLACs")).toBeInTheDocument();
  });

  it("applies custom color style when specified", () => {
    const coloredDir: MusicDirectory = {
      ...baseDirectory,
      color: "#8b5cf6",
    };
    const { container } = render(LibraryBadge, {
      props: { directory: coloredDir },
    });
    const badge = container.querySelector("span");
    expect(badge).toBeInTheDocument();
    expect(badge?.getAttribute("style")).toMatch(/139,\s*92,\s*246/);
  });

  it("shows disconnected state and tooltip when is_available is false", () => {
    const disconnectedDir: MusicDirectory = {
      ...baseDirectory,
      nickname: "External USB",
      is_available: false,
    };
    const { container, getByText } = render(LibraryBadge, {
      props: { directory: disconnectedDir },
    });
    expect(getByText("External USB")).toBeInTheDocument();
    const badge = container.querySelector("span");
    expect(badge?.getAttribute("title")).toContain("(Disconnected)");
  });

  it("supports hiding the text when showName is false", () => {
    const { queryByText } = render(LibraryBadge, {
      props: { directory: baseDirectory, showName: false },
    });
    expect(queryByText("HighRes")).toBeNull();
  });

  it("applies rounded-full, avoids glass blur, and uses solid genre chip styling by default", () => {
    const { container } = render(LibraryBadge, {
      props: { directory: baseDirectory },
    });
    const badge = container.querySelector("span");
    expect(badge).toBeInTheDocument();
    expect(badge?.classList.contains("rounded-full")).toBe(true);
    expect(badge?.classList.contains("backdrop-blur-md")).toBe(false);
    expect(badge?.classList.contains("text-brand-text-primary")).toBe(true);
    expect(badge?.getAttribute("style")).toContain("var(--color-brand-sidebar)");
  });

  it("supports xs and sm sizes", () => {
    const { container: smContainer } = render(LibraryBadge, {
      props: { directory: baseDirectory, size: "sm" },
    });
    expect(smContainer.querySelector("span")?.classList.contains("text-xs")).toBe(true);

    const { container: xsContainer } = render(LibraryBadge, {
      props: { directory: baseDirectory, size: "xs" },
    });
    expect(xsContainer.querySelector("span")?.classList.contains("text-[10px]")).toBe(true);
  });
});
