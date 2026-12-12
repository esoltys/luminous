import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import SettingsDetailSection from "./SettingsDetailSection.svelte";

describe("SettingsDetailSection", () => {
  it("renders its title as a heading above its children", () => {
    render(SettingsDetailSection, {
      title: "Account",
      children: createRawSnippet(() => ({ render: () => `<p>Inside</p>` })),
    });
    expect(screen.getByRole("heading", { name: "Account" })).toBeInTheDocument();
    expect(screen.getByText("Inside")).toBeInTheDocument();
  });
});
