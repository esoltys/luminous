import { afterEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import HeartToggle from "./HeartToggle.svelte";
import { REDUCED_MOTION_ATTRIBUTE } from "../utils/motion";

describe("HeartToggle burst ring", () => {
  afterEach(() => {
    document.documentElement.removeAttribute(REDUCED_MOTION_ATTRIBUTE);
    document.querySelectorAll(".anim-heart-ring").forEach((ring) => ring.remove());
  });

  it("bursts a ring over the heart when a song is favourited", async () => {
    render(HeartToggle, { loved: 0 });
    await fireEvent.click(screen.getByRole("button"));
    expect(document.body.querySelectorAll(".anim-heart-ring")).toHaveLength(1);
  });

  // The ring removes itself on animationend, which never fires once reduced
  // motion turns its animation off.
  it("leaves no ring behind under reduced motion", async () => {
    document.documentElement.setAttribute(REDUCED_MOTION_ATTRIBUTE, "reduce");
    render(HeartToggle, { loved: 0 });
    await fireEvent.click(screen.getByRole("button"));
    expect(document.body.querySelectorAll(".anim-heart-ring")).toHaveLength(0);
  });
});
