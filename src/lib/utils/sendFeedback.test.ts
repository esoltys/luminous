import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { openExternalUrl } from "./openExternalUrl";
import { sendFeedback } from "./sendFeedback";
import { FEEDBACK_FORM_URL } from "./supportLinks";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./openExternalUrl", () => ({ openExternalUrl: vi.fn() }));

describe("sendFeedback", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.spyOn(console, "error").mockImplementation(() => {});
  });

  it("opens the form with the version and system filled in", async () => {
    vi.mocked(invoke).mockResolvedValue("Luminous 1.0, Windows 11");

    await sendFeedback();

    expect(openExternalUrl).toHaveBeenCalledWith(
      `${FEEDBACK_FORM_URL}?usp=pp_url&entry.805130122=Luminous%201.0%2C%20Windows%2011`,
    );
  });

  it("still opens the form when the system can't be described", async () => {
    vi.mocked(invoke).mockRejectedValue(new Error("no backend"));

    await sendFeedback();

    expect(openExternalUrl).toHaveBeenCalledWith(FEEDBACK_FORM_URL);
  });
});
