import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import ChipInput from "./ChipInput.svelte";

describe("ChipInput.svelte", () => {
  it("renders one chip per value in the delimited value", () => {
    const { getByText } = render(ChipInput, { value: "Rock; Jazz Fusion; Live" });
    expect(getByText("Rock")).toBeInTheDocument();
    expect(getByText("Jazz Fusion")).toBeInTheDocument();
    expect(getByText("Live")).toBeInTheDocument();
  });

  it("renders no chips for an empty value", () => {
    const { queryByRole } = render(ChipInput, { value: "" });
    expect(queryByRole("button")).not.toBeInTheDocument();
  });

  it("commits a typed value on Enter and clears the draft", async () => {
    const { getByRole, getByText } = render(ChipInput, { value: "Rock" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.input(input, { target: { value: "Blues" } });
    await fireEvent.keyDown(input, { key: "Enter" });

    expect(getByText("Blues")).toBeInTheDocument();
    expect(input.value).toBe("");
  });

  it("commits a typed value on comma", async () => {
    const { getByRole, getByText } = render(ChipInput, { value: "" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.input(input, { target: { value: "Metal" } });
    await fireEvent.keyDown(input, { key: "," });

    expect(getByText("Metal")).toBeInTheDocument();
    expect(input.value).toBe("");
  });

  it("commits the draft on blur, not just Enter/comma", async () => {
    const { getByRole, getByText } = render(ChipInput, { value: "" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.input(input, { target: { value: "Ambient" } });
    await fireEvent.blur(input);

    expect(getByText("Ambient")).toBeInTheDocument();
  });

  it("splits a comma-separated paste into multiple chips at once", async () => {
    const { getByRole, getByText } = render(ChipInput, { value: "" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.input(input, { target: { value: "Rock, Blues, Jazz" } });
    await fireEvent.keyDown(input, { key: "Enter" });

    expect(getByText("Rock")).toBeInTheDocument();
    expect(getByText("Blues")).toBeInTheDocument();
    expect(getByText("Jazz")).toBeInTheDocument();
  });

  it("removes a chip when its remove button is clicked", async () => {
    const { getByRole, getByText, queryByText } = render(ChipInput, {
      value: "Rock; Blues",
    });

    await fireEvent.click(getByRole("button", { name: "Remove Rock" }));

    expect(queryByText("Rock")).not.toBeInTheDocument();
    expect(getByText("Blues")).toBeInTheDocument();
  });

  it("removes the last chip on Backspace when the draft is empty", async () => {
    const { getByRole, queryByText } = render(ChipInput, { value: "Rock; Blues" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.keyDown(input, { key: "Backspace" });

    expect(queryByText("Blues")).not.toBeInTheDocument();
  });

  it("does not remove a chip on Backspace while the draft still has text", async () => {
    const { getByRole, getByText } = render(ChipInput, { value: "Rock" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.input(input, { target: { value: "Blu" } });
    await fireEvent.keyDown(input, { key: "Backspace" });

    expect(getByText("Rock")).toBeInTheDocument();
  });

  it("deduplicates case-insensitively, keeping the first-seen casing", async () => {
    const { getByRole, getByText, queryAllByText } = render(ChipInput, { value: "Rock" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.input(input, { target: { value: "rock" } });
    await fireEvent.keyDown(input, { key: "Enter" });

    expect(queryAllByText(/rock/i)).toHaveLength(1);
    expect(getByText("Rock")).toBeInTheDocument();
  });

  it("does not add an empty chip for whitespace-only input", async () => {
    const { getByRole, queryByRole } = render(ChipInput, { value: "" });
    const input = getByRole("textbox") as HTMLInputElement;

    await fireEvent.input(input, { target: { value: "   " } });
    await fireEvent.keyDown(input, { key: "Enter" });

    expect(queryByRole("button")).not.toBeInTheDocument();
  });

  it("hides remove buttons and dims the input when disabled", () => {
    const { getByRole, queryByRole } = render(ChipInput, {
      value: "Rock",
      disabled: true,
    });

    expect(queryByRole("button")).not.toBeInTheDocument();
    expect((getByRole("textbox") as HTMLInputElement).disabled).toBe(true);
  });

  it("reorders chips by dragging one onto another (pointer-based, not native HTML5 DnD)", async () => {
    // Chip reordering uses pointer events rather than draggable/dragstart —
    // native HTML5 DnD never fires inside the app's Tauri webview (see the
    // comment in ChipInput.svelte), so that's the behavior worth locking in.
    const { getByText } = render(ChipInput, { value: "Metal; Progressive Metal; Symphonic Metal" });

    const dragged = getByText("Symphonic Metal");
    const target = getByText("Metal").closest("span")!;

    // jsdom doesn't implement elementFromPoint; stub it to resolve to our
    // drop target regardless of coordinates.
    const originalElementFromPoint = document.elementFromPoint;
    document.elementFromPoint = () => target;

    await fireEvent.pointerDown(dragged);
    await fireEvent.pointerMove(window, { clientX: 10, clientY: 10 });
    await fireEvent.pointerUp(window);

    document.elementFromPoint = originalElementFromPoint;

    const chipTexts = Array.from(document.querySelectorAll("span")).map((el) =>
      el.textContent?.trim(),
    );
    const order = chipTexts.filter((t): t is string =>
      ["Metal", "Progressive Metal", "Symphonic Metal"].includes(t ?? ""),
    );
    expect(order).toEqual(["Symphonic Metal", "Metal", "Progressive Metal"]);
  });

  it("reorders and removes chips via keyboard on the chip button", async () => {
    const { getByText, queryByText } = render(ChipInput, {
      value: "Metal; Progressive Metal; Symphonic Metal",
    });

    const chipBtn = getByText("Progressive Metal");
    await fireEvent.keyDown(chipBtn, { key: "ArrowLeft" });

    const chipTexts = Array.from(document.querySelectorAll("span"))
      .map((el) => el.textContent?.trim())
      .filter((t): t is string =>
        ["Metal", "Progressive Metal", "Symphonic Metal"].includes(t ?? ""),
      );
    expect(chipTexts).toEqual(["Progressive Metal", "Metal", "Symphonic Metal"]);

    await fireEvent.keyDown(getByText("Metal"), { key: "Delete" });
    expect(queryByText("Metal")).not.toBeInTheDocument();
  });

  it("is field-agnostic — works the same for a non-genre value list like artists", async () => {
    const { getByRole, getByText } = render(ChipInput, {
      value: "Artist A",
      placeholder: "Add an artist...",
    });
    const input = getByRole("textbox") as HTMLInputElement;

    expect(getByText("Artist A")).toBeInTheDocument();

    await fireEvent.input(input, { target: { value: "Artist B" } });
    await fireEvent.keyDown(input, { key: "Enter" });

    expect(getByText("Artist B")).toBeInTheDocument();
  });

  describe("suggestion dropdown keyboard navigation", () => {
    const SUGGESTIONS = ["Folk Metal", "Folk Rock", "Folktronica", "Progressive Metal", "Rock"];

    it("exposes combobox ARIA attributes only when suggestions are provided", async () => {
      const plain = render(ChipInput, { value: "" });
      const plainInput = plain.getByRole("textbox");
      expect(plainInput).not.toHaveAttribute("aria-expanded");
      expect(plainInput).not.toHaveAttribute("aria-controls");
      plain.unmount();

      const { getByRole, queryByRole } = render(ChipInput, {
        value: "",
        suggestions: SUGGESTIONS,
      });
      const combo = getByRole("combobox");
      expect(combo).toHaveAttribute("aria-autocomplete", "list");
      expect(combo).toHaveAttribute("aria-expanded", "false");
      expect(combo).not.toHaveAttribute("aria-controls");

      await fireEvent.focus(combo);
      await fireEvent.input(combo, { target: { value: "Folk" } });

      const listbox = getByRole("listbox");
      expect(combo).toHaveAttribute("aria-expanded", "true");
      expect(combo).toHaveAttribute("aria-controls", listbox.id);
      expect(combo).not.toHaveAttribute("aria-activedescendant");
      expect(queryByRole("option", { name: "Folk Metal" })).toHaveAttribute(
        "aria-selected",
        "false",
      );
    });

    it("steps through suggestions with ArrowDown and ArrowUp, wrapping at both ends", async () => {
      const { getByRole, getAllByRole } = render(ChipInput, {
        value: "",
        suggestions: SUGGESTIONS,
      });
      const combo = getByRole("combobox");

      await fireEvent.focus(combo);
      await fireEvent.input(combo, { target: { value: "Folk" } });

      const options = getAllByRole("option");
      expect(options.map((o) => o.textContent?.trim())).toEqual([
        "Folk Metal",
        "Folk Rock",
        "Folktronica",
      ]);

      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      expect(combo).toHaveAttribute("aria-activedescendant", options[0].id);
      expect(options[0]).toHaveAttribute("aria-selected", "true");

      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      expect(combo).toHaveAttribute("aria-activedescendant", options[1].id);

      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      expect(combo).toHaveAttribute("aria-activedescendant", options[2].id);

      // Wrap from end back to start
      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      expect(combo).toHaveAttribute("aria-activedescendant", options[0].id);

      // Wrap from start back to end
      await fireEvent.keyDown(combo, { key: "ArrowUp" });
      expect(combo).toHaveAttribute("aria-activedescendant", options[2].id);
    });

    it("picks the highlighted suggestion on Enter and commits raw draft when none is active", async () => {
      const { getByRole, getByText, queryByRole } = render(ChipInput, {
        value: "",
        suggestions: SUGGESTIONS,
      });
      const combo = getByRole("combobox") as HTMLInputElement;

      await fireEvent.focus(combo);
      await fireEvent.input(combo, { target: { value: "Folk" } });
      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      await fireEvent.keyDown(combo, { key: "Enter" });

      expect(getByText("Folk Rock")).toBeInTheDocument();
      expect(combo.value).toBe("");
      expect(queryByRole("listbox")).not.toBeInTheDocument();

      // With no highlighted suggestion, Enter commits the typed draft literally
      await fireEvent.input(combo, { target: { value: "Folk" } });
      await fireEvent.keyDown(combo, { key: "Enter" });
      expect(getByText("Folk")).toBeInTheDocument();
    });

    it("commits draft literally on comma even when a suggestion is highlighted", async () => {
      const { getByRole, getByText, queryByText } = render(ChipInput, {
        value: "",
        suggestions: SUGGESTIONS,
      });
      const combo = getByRole("combobox");

      await fireEvent.focus(combo);
      await fireEvent.input(combo, { target: { value: "Folk" } });
      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      await fireEvent.keyDown(combo, { key: "," });

      expect(getByText("Folk")).toBeInTheDocument();
      expect(queryByText("Folk Metal")).not.toBeInTheDocument();
    });

    it("dismisses open suggestions on Escape and stops propagation, then bubbles when closed", async () => {
      let windowEscapes = 0;
      const onWindowKeydown = (e: KeyboardEvent) => {
        if (e.key === "Escape") windowEscapes++;
      };
      window.addEventListener("keydown", onWindowKeydown);

      try {
        const { getByRole, queryByRole } = render(ChipInput, {
          value: "",
          suggestions: SUGGESTIONS,
        });
        const combo = getByRole("combobox");

        await fireEvent.focus(combo);
        await fireEvent.input(combo, { target: { value: "Folk" } });
        expect(getByRole("listbox")).toBeInTheDocument();

        // First Escape closes dropdown and stops propagation to window/Modal
        await fireEvent.keyDown(combo, { key: "Escape" });
        expect(queryByRole("listbox")).not.toBeInTheDocument();
        expect(combo).toHaveAttribute("aria-expanded", "false");
        expect(windowEscapes).toBe(0);

        // Second Escape bubbles so an enclosing Modal can close
        await fireEvent.keyDown(combo, { key: "Escape" });
        expect(windowEscapes).toBe(1);

        // ArrowDown reopens the dismissed dropdown at index 0
        await fireEvent.keyDown(combo, { key: "ArrowDown" });
        expect(getByRole("listbox")).toBeInTheDocument();
        expect(getByRole("option", { name: "Folk Metal" })).toHaveAttribute(
          "aria-selected",
          "true",
        );
      } finally {
        window.removeEventListener("keydown", onWindowKeydown);
      }
    });

    it("resets active highlight when typing narrows the match list", async () => {
      const { getByRole, getAllByRole } = render(ChipInput, {
        value: "",
        suggestions: SUGGESTIONS,
      });
      const combo = getByRole("combobox");

      await fireEvent.focus(combo);
      await fireEvent.input(combo, { target: { value: "Folk" } });
      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      expect(combo).toHaveAttribute("aria-activedescendant");

      await fireEvent.input(combo, { target: { value: "Folkt" } });
      expect(combo).not.toHaveAttribute("aria-activedescendant");
      expect(getAllByRole("option")[0]).toHaveAttribute("aria-selected", "false");
    });

    it("unifies mouse hover with keyboard activeIndex so only one option is highlighted", async () => {
      const { getByRole, getAllByRole } = render(ChipInput, {
        value: "",
        suggestions: SUGGESTIONS,
      });
      const combo = getByRole("combobox");

      await fireEvent.focus(combo);
      await fireEvent.input(combo, { target: { value: "Folk" } });
      const options = getAllByRole("option");

      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      expect(options[0]).toHaveAttribute("aria-selected", "true");

      await fireEvent.mouseEnter(options[2]);
      expect(options[0]).toHaveAttribute("aria-selected", "false");
      expect(options[2]).toHaveAttribute("aria-selected", "true");
      expect(combo).toHaveAttribute("aria-activedescendant", options[2].id);

      await fireEvent.mouseDown(options[2]);
      expect(combo).toHaveAttribute("aria-expanded", "false");
    });

    it("works with artist suggestions identically to genre suggestions", async () => {
      const { getByRole, getByText } = render(ChipInput, {
        value: "",
        suggestions: ["Alice In Chains", "Opeth", "Porcupine Tree"],
      });
      const combo = getByRole("combobox");

      await fireEvent.focus(combo);
      await fireEvent.input(combo, { target: { value: "op" } });
      await fireEvent.keyDown(combo, { key: "ArrowDown" });
      await fireEvent.keyDown(combo, { key: "Enter" });

      expect(getByText("Opeth")).toBeInTheDocument();
    });
  });
});
