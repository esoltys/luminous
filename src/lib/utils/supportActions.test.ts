import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { reportProblem, sendFeedback } from "./supportActions";
import { openExternalUrl } from "./openExternalUrl";
import { FEEDBACK_FORM_URL, REPORT_BUG_URL } from "./supportLinks";
import { toastStore } from "../stores/toast.svelte";
import { i18n } from "../stores/i18n.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./openExternalUrl", () => ({ openExternalUrl: vi.fn() }));

const environment = "Luminous 2026.12.1, Windows 11 (build 26100) x86_64, GPU: Radeon & co";

describe("reportProblem", () => {
  const show = vi.spyOn(toastStore, "show");

  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(openExternalUrl).mockReset();
    show.mockClear();
    i18n.currentLocale = "en-CA";
  });

  function prepared(file: string | null, shown: boolean) {
    vi.mocked(invoke).mockResolvedValue({ environment, file, shown });
  }

  it("opens the form with only the technical details filled in", async () => {
    prepared("C:\\Users\\someone\\Downloads\\luminous-diagnostics.txt", true);
    await reportProblem();

    const url = new URL(vi.mocked(openExternalUrl).mock.calls[0][0]);
    expect([...url.searchParams.keys()]).toEqual(["template", "environment"]);
    expect(url.searchParams.get("environment")).toBe(environment);
    // Named in the toast, without the folder it is in.
    expect(show).toHaveBeenCalledWith(
      expect.stringContaining("Look over luminous-diagnostics.txt"),
      "info",
    );
  });

  it("says where the file is when the file manager could not show it", async () => {
    prepared("/home/someone/Downloads/luminous-diagnostics.txt", false);
    await reportProblem();

    expect(openExternalUrl).toHaveBeenCalledOnce();
    expect(show).toHaveBeenCalledWith(
      expect.stringContaining("/home/someone/Downloads/luminous-diagnostics.txt"),
      "warning",
    );
  });

  it("still opens the form, and says so, when the file could not be saved", async () => {
    prepared(null, false);
    await reportProblem();

    expect(openExternalUrl).toHaveBeenCalledWith(expect.stringContaining("&environment="));
    expect(show).toHaveBeenCalledWith(expect.any(String), "error");
  });

  it("opens the bare form when the backend can't be reached", async () => {
    vi.mocked(invoke).mockRejectedValue("gone");
    vi.spyOn(console, "error").mockImplementationOnce(() => {});
    await reportProblem();

    expect(openExternalUrl).toHaveBeenCalledWith(REPORT_BUG_URL);
    expect(show).toHaveBeenCalledWith(expect.any(String), "error");
  });

  it("prepares one report for a double click", async () => {
    prepared("/tmp/luminous-diagnostics.txt", true);
    await Promise.all([reportProblem(), reportProblem()]);

    expect(invoke).toHaveBeenCalledOnce();
    expect(openExternalUrl).toHaveBeenCalledOnce();
  });
});

describe("sendFeedback", () => {
  let consoleError: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    vi.clearAllMocks();
    consoleError = vi.spyOn(console, "error").mockImplementation(() => {});
  });

  afterEach(() => {
    consoleError.mockRestore();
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
