<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { expect } from "storybook/test";
  import RowHeightsPanel from "./RowHeightsPanel.svelte";

  const { Story } = defineMeta({
    title: "Foundations/List rows",
    component: RowHeightsPanel,
    parameters: { layout: "fullscreen" },
  });

  // Sub-pixel noise is not a height difference.
  const toTenth = (px: number) => Math.round(px * 10) / 10;

  /**
   * Lists that sit side by side only line up while every kind of row is the same height (#3309).
   * jsdom has no layout, so this is checked here, in the browser run.
   */
  async function rowsShareOneHeight({ canvasElement }: { canvasElement: HTMLElement }) {
    const rows = [...canvasElement.querySelectorAll("[data-card-primary]")].map((button) => ({
      name: button.getAttribute("aria-label"),
      height: (button.parentElement as HTMLElement).getBoundingClientRect().height,
    }));
    await expect(rows.length).toBeGreaterThanOrEqual(9);
    const [first] = rows;
    // Compared as one list, so a failure names every row and its height.
    await expect(rows.map((r) => `${r.name}: ${toTenth(r.height)}`)).toEqual(
      rows.map((r) => `${r.name}: ${toTenth(first.height)}`),
    );
  }
</script>

<Story name="Plain" args={{ appearance: "plain" }} play={rowsShareOneHeight} />
<Story name="Boxed" args={{ appearance: "boxed" }} play={rowsShareOneHeight} />
<Story
  name="Hearts and stars"
  args={{ appearance: "plain", ratingStyle: "both" }}
  play={rowsShareOneHeight}
/>
