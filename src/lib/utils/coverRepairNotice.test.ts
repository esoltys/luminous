import { describe, expect, it } from "vitest";
import { toastStore } from "$lib/stores/toast.svelte";
import { announceCoverRepair } from "./coverRepairNotice";

describe("announceCoverRepair", () => {
  it("says why a source is syncing, once", () => {
    announceCoverRepair("Files.fm");
    announceCoverRepair("Files.fm");

    expect(toastStore.messages).toHaveLength(1);
    expect(toastStore.messages[0].text).toContain("Files.fm");
  });
});
