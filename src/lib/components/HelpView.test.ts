import "@testing-library/jest-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render } from "@testing-library/svelte";
import HelpView from "./HelpView.svelte";
import { openExternalUrl } from "../utils/openExternalUrl";
import { reportProblem } from "../utils/reportProblem";
import { sendFeedback } from "../utils/sendFeedback";
import { walkthroughStore } from "../stores/walkthrough.svelte";
import { i18n } from "../stores/i18n.svelte";

vi.mock("../utils/openExternalUrl", () => ({ openExternalUrl: vi.fn() }));
vi.mock("../utils/reportProblem", () => ({ reportProblem: vi.fn() }));
vi.mock("../utils/sendFeedback", () => ({ sendFeedback: vi.fn() }));

describe("HelpView.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    i18n.currentLocale = "en-CA";
  });
  afterEach(() => vi.restoreAllMocks());

  it("offers seven named directions, each described", () => {
    const { getAllByRole, getByRole } = render(HelpView);
    expect(getAllByRole("button")).toHaveLength(7);
    expect(getByRole("button", { name: /^User guide/ })).toHaveAccessibleName(
      /on the web.*Opens in your browser/,
    );
    expect(getByRole("button", { name: /^Walkthrough/ })).not.toHaveAccessibleName(/browser/);
  });

  it.each([
    ["User guide", "https://esoltys.dev/luminous/guide/en/"],
    ["Luminous homepage", "https://esoltys.dev/luminous"],
    ["Reddit community", "https://www.reddit.com/r/LuminousMusicPlayer/"],
    ["GitHub repository", "https://github.com/esoltys/luminous"],
  ])("opens %s in the browser", async (name, url) => {
    const { getByRole } = render(HelpView);
    await fireEvent.click(getByRole("button", { name: new RegExp(`^${name}`) }));
    expect(openExternalUrl).toHaveBeenCalledWith(url);
  });

  it("opens the guide in the app's language", async () => {
    await i18n.setLocale("fr-CA");
    const { getByRole } = render(HelpView);
    await fireEvent.click(getByRole("button", { name: /^Guide d'utilisation/ }));
    expect(openExternalUrl).toHaveBeenCalledWith("https://esoltys.dev/luminous/guide/fr/");
  });

  it("starts the walkthrough in the app and reports problems through the shared flow", async () => {
    const start = vi.spyOn(walkthroughStore, "start").mockImplementation(() => {});
    const { getByRole } = render(HelpView);

    await fireEvent.click(getByRole("button", { name: /^Walkthrough/ }));
    expect(start).toHaveBeenCalledOnce();
    expect(openExternalUrl).not.toHaveBeenCalled();

    await fireEvent.click(getByRole("button", { name: /^Report a problem/ }));
    expect(reportProblem).toHaveBeenCalledOnce();

    await fireEvent.click(getByRole("button", { name: /^Send feedback/ }));
    expect(sendFeedback).toHaveBeenCalledOnce();
  });

  it("says when there is no connection, as it comes and goes", async () => {
    const connection = vi.spyOn(navigator, "onLine", "get").mockReturnValue(true);
    const { getByRole } = render(HelpView);
    expect(getByRole("status")).toBeEmptyDOMElement();

    connection.mockReturnValue(false);
    await fireEvent(window, new Event("offline"));
    expect(getByRole("status")).toHaveTextContent("You’re offline.");
    expect(getByRole("button", { name: /^Walkthrough/ })).toBeEnabled();

    connection.mockReturnValue(true);
    await fireEvent(window, new Event("online"));
    expect(getByRole("status")).toBeEmptyDOMElement();
  });
});
