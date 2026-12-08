import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { createRawSnippet } from "svelte";
import { render, screen, fireEvent } from "@testing-library/svelte";
import PlaylistRowShell from "./PlaylistRowShell.svelte";

const cover = createRawSnippet(() => ({ render: () => "<span data-testid='cover'></span>" }));

describe("PlaylistRowShell", () => {
  it("renders title, subtitle, count, updated date, and leading tint", () => {
    render(PlaylistRowShell, {
      title: "Evening Mix",
      subtitleLabel: "Moment mix",
      updatedLabel: "2 days ago",
      trackCount: 12,
      tintClass: "bg-brand-accent/10 border-brand-accent/20",
      onClick: () => {},
      cover,
    });

    expect(screen.getByText("Evening Mix")).toBeInTheDocument();
    expect(screen.getByText("Moment mix")).toBeInTheDocument();
    expect(screen.getByText("12 songs")).toBeInTheDocument();
    expect(screen.getByText("2 days ago")).toBeInTheDocument();
    expect(screen.getByTestId("cover").parentElement!.className).toContain("bg-brand-accent/10");
  });

  it("prefers custom countLabel and routes primary click", async () => {
    const onClick = vi.fn();
    render(PlaylistRowShell, {
      title: "Radio Favorites",
      countLabel: "4 stations",
      trackCount: 4,
      onClick,
      cover,
    });

    expect(screen.getByText("4 stations")).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: "Radio Favorites" }));
    expect(onClick).toHaveBeenCalledOnce();
  });
});
