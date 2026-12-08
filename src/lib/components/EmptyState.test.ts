import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import { MusicNotesIcon } from "phosphor-svelte";
import EmptyState from "./EmptyState.svelte";

describe("EmptyState.svelte", () => {
  it("renders title and subtitle in non-card mode", () => {
    const { getByRole, getByText, container } = render(EmptyState, {
      props: {
        icon: MusicNotesIcon,
        title: "No tags yet",
        subtitle: "Right-click a song to tag it.",
      },
    });

    const heading = getByRole("heading", { name: "No tags yet" });
    expect(heading).toHaveClass("text-sm");
    expect(getByText("Right-click a song to tag it.")).toBeInTheDocument();

    const root = container.firstElementChild as HTMLElement;
    expect(root).toHaveClass("text-center", "select-none");
    expect(root).not.toHaveClass("border-dashed");
  });

  it("renders card container and larger heading when card is true", () => {
    const { getByRole, getByText, container } = render(EmptyState, {
      props: {
        icon: MusicNotesIcon,
        title: "No playlists yet",
        subtitle: "Create your first playlist.",
        card: true,
      },
    });

    expect(getByRole("heading", { name: "No playlists yet" })).toHaveClass("text-base");
    expect(getByText("Create your first playlist.")).toBeInTheDocument();

    const root = container.firstElementChild as HTMLElement;
    expect(root).toHaveClass("border-dashed", "rounded-xl", "text-center");
  });

  it("toggles pulse animation on the icon via the pulse prop", () => {
    const { container: pulsing } = render(EmptyState, {
      props: { icon: MusicNotesIcon, title: "Empty" },
    });
    expect(pulsing.querySelector("svg")).toHaveClass("animate-pulse");

    const { container: staticIcon } = render(EmptyState, {
      props: { icon: MusicNotesIcon, title: "Empty", pulse: false },
    });
    expect(staticIcon.querySelector("svg")).not.toHaveClass("animate-pulse");
  });

  it("renders optional children snippet", () => {
    const children = createRawSnippet(() => ({
      render: () => '<button type="button">Reset filters</button>',
    }));

    const { getByRole } = render(EmptyState, {
      props: {
        icon: MusicNotesIcon,
        title: "Nothing here",
        card: true,
        children,
      },
    });

    expect(getByRole("button", { name: "Reset filters" })).toBeInTheDocument();
  });
});
