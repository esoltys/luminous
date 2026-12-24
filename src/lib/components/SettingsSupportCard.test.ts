import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import SettingsSupportCard from "./SettingsSupportCard.svelte";
import { i18n } from "../stores/i18n.svelte";
import { openExternalUrl } from "../utils/openExternalUrl";

vi.mock("../utils/openExternalUrl", () => ({ openExternalUrl: vi.fn() }));

describe("SettingsSupportCard.svelte", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await i18n.setLocale("en-CA");
  });

  it("renders the heading and the pay-what-you-want pitch", () => {
    const { getByRole, getByText } = render(SettingsSupportCard);

    expect(getByRole("heading", { name: 'Remember "Shareware"?' })).toBeInTheDocument();
    expect(
      getByText(/Luminous is free and open source, and the player always will be\./),
    ).toBeInTheDocument();
  });

  it.each([
    ["Tip me on Ko-fi", "https://ko-fi.com/K3K711LEE"],
    ["Tip me on PayPal", "https://paypal.me/ericjamessoltys"],
    ["Sponsor on GitHub", "https://github.com/sponsors/esoltys"],
  ])("opens the right page from the %s button", async (name, url) => {
    const { getByRole } = render(SettingsSupportCard);

    await fireEvent.click(getByRole("button", { name }));
    expect(openExternalUrl).toHaveBeenCalledWith(url);
  });

  it("adds the Store add-ons sentence only when asked to", () => {
    const without = render(SettingsSupportCard);
    expect(without.queryByText(/cosmetic add-ons/)).toBeNull();
    without.unmount();

    const { getByText } = render(SettingsSupportCard, { showStoreNote: true });
    expect(
      getByText(/The Microsoft Store version of Luminous also offers cosmetic add-ons/),
    ).toBeInTheDocument();
  });

  it("localizes the heading, pitch and buttons", async () => {
    await i18n.setLocale("fr-CA");
    const { getByRole, getByText } = render(SettingsSupportCard, { showStoreNote: true });

    expect(
      getByRole("heading", { name: /Vous vous souvenez du « shareware »/ }),
    ).toBeInTheDocument();
    expect(getByText(/Luminous est gratuit et à code source ouvert/)).toBeInTheDocument();
    expect(getByRole("button", { name: "Me soutenir sur Ko-fi" })).toBeInTheDocument();
    expect(getByRole("button", { name: "Me soutenir via PayPal" })).toBeInTheDocument();
    expect(getByRole("button", { name: "Devenir sponsor sur GitHub" })).toBeInTheDocument();
    expect(getByText(/La version Microsoft Store de Luminous/)).toBeInTheDocument();
  });
});
