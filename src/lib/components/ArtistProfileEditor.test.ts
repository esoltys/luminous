import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import ArtistProfileEditor from "./ArtistProfileEditor.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { i18n } from "../stores/i18n.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

describe("ArtistProfileEditor", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    collectionStore.artistProfiles = {};
    await i18n.setLocale("en-US");
  });

  it("does not render when isOpen is false", () => {
    const { container } = render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: false,
        onClose: vi.fn(),
      },
    });
    expect(container.querySelector('[role="dialog"]')).toBeNull();
  });

  it("renders when isOpen is true and populates existing data", () => {
    collectionStore.artistProfiles = {
      "shania twain": {
        artist_key: "Shania Twain",
        website: "https://www.shaniatwain.com",
        tags: ["country", "pop"],
        social_links: [{ platform: "instagram", handle_or_url: "@shaniatwain" }],
        bio: "Legendary country pop star",
      },
    };

    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(screen.getByDisplayValue("https://www.shaniatwain.com")).toBeTruthy();
    expect(screen.getByText("country")).toBeTruthy();
    expect(screen.getByText("pop")).toBeTruthy();
    expect(screen.getByDisplayValue("Legendary country pop star")).toBeTruthy();
    expect(screen.getByDisplayValue("@shaniatwain")).toBeTruthy();
  });

  it("adds and removes tags", async () => {
    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    const tagInput = screen.getByPlaceholderText(/Add a tag/i);
    await fireEvent.input(tagInput, { target: { value: "canadian" } });
    await fireEvent.keyDown(tagInput, { key: "Enter" });

    expect(screen.getByText("canadian")).toBeTruthy();

    const removeBtn = screen.getByTitle(/Remove tag canadian/i);
    await fireEvent.click(removeBtn);
    expect(screen.queryByText("canadian")).toBeNull();
  });

  it("preserves the case the user typed instead of lowercasing tags", async () => {
    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    const tagInput = screen.getByPlaceholderText(/Add a tag/i);
    await fireEvent.input(tagInput, { target: { value: "Canadian" } });
    await fireEvent.keyDown(tagInput, { key: "Enter" });

    expect(screen.getByText("Canadian")).toBeTruthy();
    expect(screen.queryByText("canadian")).toBeNull();
  });

  it("re-cases an existing tag in place when re-typed with different casing", async () => {
    collectionStore.artistProfiles = {
      "shania twain": {
        artist_key: "Shania Twain",
        website: null,
        tags: ["canadian"],
        social_links: [],
        bio: null,
      },
    };

    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    const tagInput = screen.getByPlaceholderText(/Add a tag/i);
    await fireEvent.input(tagInput, { target: { value: "Canadian" } });
    await fireEvent.keyDown(tagInput, { key: "Enter" });

    expect(screen.getByText("Canadian")).toBeTruthy();
    expect(screen.queryByText("canadian")).toBeNull();
    // Re-casing replaces the existing pill rather than adding a duplicate
    expect(screen.getAllByTitle(/Remove tag/i).length).toBe(1);
  });

  it("adds and removes social links", async () => {
    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    expect(screen.queryByTitle(/Remove link/i)).toBeNull();

    const addLinkBtn = screen.getByRole("button", { name: /Add Link/i });
    await fireEvent.click(addLinkBtn);

    const inputsAfterAdd = screen.getAllByRole("textbox");
    expect(inputsAfterAdd.length).toBeGreaterThan(1);
    const removeBtn = screen.getByTitle(/Remove link/i);
    expect(removeBtn).toBeInTheDocument();

    await fireEvent.click(removeBtn);

    expect(screen.queryByTitle(/Remove link/i)).toBeNull();
    expect(screen.getAllByRole("textbox").length).toBe(inputsAfterAdd.length - 1);
  });

  it("saves profile and calls onClose", async () => {
    const mockSave = vi.fn().mockResolvedValue({
      artist_key: "Shania Twain",
      website: "https://shaniatwain.com",
      tags: ["country"],
      social_links: [],
      bio: "Country artist",
    });
    vi.spyOn(collectionStore, "saveArtistProfile").mockImplementation(mockSave);

    const onClose = vi.fn();
    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose,
      },
    });

    const websiteInput = screen.getByLabelText(/Website/i);
    await fireEvent.input(websiteInput, { target: { value: "https://shaniatwain.com" } });

    const tagInput = screen.getByPlaceholderText(/Add a tag/i);
    await fireEvent.input(tagInput, { target: { value: "country" } });
    await fireEvent.keyDown(tagInput, { key: "Enter" });

    const saveBtn = screen.getByRole("button", { name: /Save/i });
    await fireEvent.click(saveBtn);

    expect(mockSave).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("shows the stored country by name and saves what the user types as a code", async () => {
    collectionStore.artistProfiles = {
      rush: { artist_key: "Rush", tags: [], social_links: [], country: "CA" },
    };
    const mockSave = vi.fn().mockResolvedValue({ artist_key: "Rush", tags: [], social_links: [] });
    vi.spyOn(collectionStore, "saveArtistProfile").mockImplementation(mockSave);
    render(ArtistProfileEditor, {
      props: { artistName: "Rush", isOpen: true, onClose: vi.fn() },
    });

    const input = screen.getByLabelText("Country");
    expect((input as HTMLInputElement).value).toBe("Canada");
    await fireEvent.input(input, { target: { value: "finland" } });
    await fireEvent.click(screen.getByRole("button", { name: /Save/i }));
    expect(mockSave).toHaveBeenCalledWith(expect.objectContaining({ country: "FI" }));

    mockSave.mockClear();
    await fireEvent.input(input, { target: { value: "" } });
    await fireEvent.click(screen.getByRole("button", { name: /Save/i }));
    expect(mockSave).toHaveBeenCalledWith(expect.objectContaining({ country: null }));
  });

  it("refuses to save an unrecognised country", async () => {
    const mockSave = vi.fn();
    vi.spyOn(collectionStore, "saveArtistProfile").mockImplementation(mockSave);
    const onClose = vi.fn();
    render(ArtistProfileEditor, {
      props: { artistName: "Rush", isOpen: true, onClose },
    });

    await fireEvent.input(screen.getByLabelText("Country"), { target: { value: "Narnia" } });
    await fireEvent.click(screen.getByRole("button", { name: /Save/i }));

    expect(mockSave).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("alert")).toBeTruthy();
  });

  it("renders localized text when locale is French", async () => {
    await i18n.setLocale("fr-CA");

    render(ArtistProfileEditor, {
      props: {
        artistName: "Big Wreck",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    expect(screen.getByText(/Modifier l'artiste/i)).toBeTruthy();
    expect(screen.getByText("Enregistrer")).toBeTruthy();
    expect(screen.getByText("Annuler")).toBeTruthy();
    expect(screen.getByText(/Aucun lien ajouté pour le moment/i)).toBeTruthy();
  });

  it("portals modal dialog to document.body with internal scrolling and z-50 overlay", () => {
    render(ArtistProfileEditor, {
      props: {
        artistName: "The American Dollar",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    const dialog = screen.getByRole("dialog");
    expect(dialog).toBeTruthy();
    // Verify dialog parent is portaled to document.body with z-50
    const backdrop = dialog.parentElement;
    expect(backdrop?.parentElement).toBe(document.body);
    expect(backdrop?.classList.contains("z-50")).toBe(true);

    // Verify modal dialog structure has max-height and flex-col
    expect(dialog.classList.contains("flex-col")).toBe(true);
    expect(dialog.classList.contains("overflow-hidden")).toBe(true);
  });

  it("refreshes profile from backend on open so externally written tags are preserved", async () => {
    collectionStore.artistProfiles = {
      "shania twain": {
        artist_key: "Shania Twain",
        website: "https://www.shaniatwain.com",
        tags: ["Country"],
        social_links: [],
        bio: null,
      },
    };

    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_artist_profile") {
        return Promise.resolve({
          artist_key: "Shania Twain",
          website: "https://www.shaniatwain.com",
          tags: ["Country", "Award-Winning"],
          social_links: [],
          bio: null,
        });
      }
      return Promise.resolve(undefined);
    });

    const mockSave = vi.fn().mockResolvedValue({
      artist_key: "Shania Twain",
      website: "https://www.shaniatwain.com",
      tags: ["Country", "Award-Winning"],
      social_links: [],
      bio: "Updated bio",
    });
    vi.spyOn(collectionStore, "saveArtistProfile").mockImplementation(mockSave);

    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose: vi.fn(),
      },
    });

    await waitFor(() => {
      expect(screen.getByText("Award-Winning")).toBeTruthy();
    });

    const bioInput = screen.getByPlaceholderText(/Add a bio or background notes/i);
    await fireEvent.input(bioInput, { target: { value: "Updated bio" } });
    await fireEvent.click(screen.getByRole("button", { name: /Save/i }));

    expect(mockSave).toHaveBeenCalledWith(
      expect.objectContaining({
        artist_key: "Shania Twain",
        tags: ["Country", "Award-Winning"],
        bio: "Updated bio",
      }),
    );
  });

  it("closes only MarkdownEditor on Escape when opened over ArtistProfileEditor", async () => {
    const onClose = vi.fn();
    render(ArtistProfileEditor, {
      props: {
        artistName: "Shania Twain",
        isOpen: true,
        onClose,
      },
    });

    await fireEvent.click(screen.getByRole("button", { name: /Edit Markdown/i }));
    await waitFor(() => {
      expect(screen.getAllByRole("dialog")).toHaveLength(2);
    });

    await fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(screen.getAllByRole("dialog")).toHaveLength(1);
    });
    expect(onClose).not.toHaveBeenCalled();

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
