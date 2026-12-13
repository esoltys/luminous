import { describe, it, expect } from "vitest";
import { builtinPresetLabel } from "./eqPresets";

// The backend's `BUILTIN_PRESETS`, in picker order.
const BUILTINS = [
  "Flat",
  "Classical",
  "Club",
  "Dance",
  "Full Bass",
  "Full Bass & Treble",
  "Full Treble",
  "Laptop Speakers/Headphones",
  "Large Hall",
  "Live",
  "Party",
  "Pop",
  "Reggae",
  "Rock",
  "Ska",
  "Soft",
  "Soft Rock",
  "Techno",
];

describe("builtinPresetLabel", () => {
  it("has a translated label for every built-in, in sentence case", () => {
    for (const name of BUILTINS) {
      expect(builtinPresetLabel(name).toLowerCase()).toBe(name.toLowerCase());
    }
    expect(builtinPresetLabel("Full Bass & Treble")).toBe("Full bass & treble");
    expect(builtinPresetLabel("Laptop Speakers/Headphones")).toBe("Laptop speakers/headphones");
  });

  it("shows a name with no locale key as stored", () => {
    expect(builtinPresetLabel("Bass Boost")).toBe("Bass Boost");
    expect(builtinPresetLabel("My own preset")).toBe("My own preset");
  });
});
