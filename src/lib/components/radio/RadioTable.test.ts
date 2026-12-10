import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import RadioTable, { type RadioTableRow } from "./RadioTable.svelte";
import RadioStationCard from "./RadioStationCard.svelte";
import RadioStationRowCard from "./RadioStationRowCard.svelte";
import StationListModal from "./StationListModal.svelte";
import { radioStore } from "../../stores/radio.svelte";
import { DEFAULT_RADIO_VISIBLE_COLUMNS } from "../../utils/radioColumns";
import type { RadioDirectoryStation } from "../../types";

const mockInvoke = vi.hoisted(() => vi.fn().mockResolvedValue(null));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

const sampleStation: RadioDirectoryStation = {
  stationuuid: "uuid-1",
  name: "Christmas FM Non-stop!",
  urlResolved: "https://stream.example.com/xmas.aac",
  homepage: "https://www.christmasfm.com",
  favicon: "",
  tags: "advent, canti natalizi, canzoni di natale",
  country: "Finland",
  countrycode: "FI",
  language: "finnish",
  codec: "AAC",
  bitrate: 128,
  hls: false,
  votes: 42,
  clickcount: 1500,
  lastcheckok: true,
  changeuuid: "c-1",
  updatedAt: 1700000000,
  playable: true,
  reducedQuality: false,
};

const secondStation: RadioDirectoryStation = {
  ...sampleStation,
  stationuuid: "uuid-2",
  name: "Radio Armisa",
  country: "Italy",
  countrycode: "IT",
  language: "italian",
  codec: "MP3",
  bitrate: 320,
  tags: "anni 80, anni 90",
  clickcount: 900,
};

function makeRows(): RadioTableRow[] {
  return [
    { key: sampleStation.stationuuid, station: sampleStation, underlyingIndex: 0 },
    { key: secondStation.stationuuid, station: secondStation, underlyingIndex: 1 },
  ];
}

describe("RadioTable.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    Object.assign(radioStore.visibleColumns, DEFAULT_RADIO_VISIBLE_COLUMNS);
  });

  it("renders station columns (name, country, tags, codec, bitrate, popularity, pin)", () => {
    const { getByText } = render(RadioTable, {
      props: {
        rows: makeRows(),
        mode: "discover",
        onRowDoubleClick: vi.fn(),
      },
    });

    expect(getByText("Christmas FM Non-stop!")).toBeInTheDocument();
    expect(getByText("Finland")).toBeInTheDocument();
    expect(getByText("AAC")).toBeInTheDocument();
    expect(getByText("128 kbps")).toBeInTheDocument();
    expect(getByText("advent")).toBeInTheDocument();
    expect(getByText("Very high")).toBeInTheDocument();
    expect(getByText("Very low")).toBeInTheDocument();
  });

  it("toggles columns independently via the column selector on header right-click", async () => {
    const { getByTestId, queryByText, getByText } = render(RadioTable, {
      props: {
        rows: makeRows(),
        mode: "discover",
        onRowDoubleClick: vi.fn(),
      },
    });

    expect(queryByText("Finnish")).not.toBeInTheDocument();

    const header = getByTestId("radio-table-header").querySelector("[role='row']")!;
    await fireEvent.contextMenu(header, { clientX: 100, clientY: 100 });
    await tick();

    const menu = getByTestId("column-selector-menu");
    expect(menu).toBeInTheDocument();

    radioStore.toggleColumn("language");
    await tick();

    expect(getByText("Finnish")).toBeInTheDocument();
  });

  it("supports row selection and double-click playback", async () => {
    const onRowDoubleClick = vi.fn();
    const { container } = render(RadioTable, {
      props: {
        rows: makeRows(),
        mode: "discover",
        onRowDoubleClick,
      },
    });

    const rows = container.querySelectorAll("[data-radio-row]");
    expect(rows).toHaveLength(2);

    await fireEvent.click(rows[0]);
    expect(rows[0]).toHaveClass("bg-brand-accent/20");

    await fireEvent.dblClick(rows[1]);
    expect(onRowDoubleClick).toHaveBeenCalledTimes(1);
    expect(onRowDoubleClick.mock.calls[0][0].station.stationuuid).toBe("uuid-2");
  });

  it("displays offline stations like offline songs while allowing retry (#2737)", async () => {
    const onRowDoubleClick = vi.fn();
    const offlineStation: RadioDirectoryStation = {
      ...sampleStation,
      stationuuid: "uuid-offline",
      name: "Wild 104.7",
      unavailable: true,
    };
    const unsupportedStation: RadioDirectoryStation = {
      ...sampleStation,
      stationuuid: "uuid-unsupported",
      name: "Unsupported FM",
      playable: false,
    };
    const rows: RadioTableRow[] = [
      { key: "uuid-offline", station: offlineStation },
      { key: "uuid-unsupported", station: unsupportedStation },
    ];

    const { container, getByText, getByRole } = render(RadioTable, {
      props: {
        rows,
        mode: "discover",
        onRowDoubleClick,
      },
    });

    const renderedRows = container.querySelectorAll('[data-radio-row="true"]');
    expect(renderedRows).toHaveLength(2);

    // Offline row is dimmed and struck through with a retry warning icon, but not cursor-not-allowed.
    expect(renderedRows[0]).toHaveClass("opacity-50");
    expect(renderedRows[0]).not.toHaveClass("cursor-not-allowed");
    expect(getByText("Wild 104.7")).toHaveClass("line-through");
    expect(
      getByRole("img", { name: "Station offline — click to try connecting again" }),
    ).toBeInTheDocument();

    // Double-clicking the offline row still retries playback.
    await fireEvent.dblClick(renderedRows[0]);
    expect(onRowDoubleClick).toHaveBeenCalledTimes(1);
    expect(onRowDoubleClick.mock.calls[0][0].station.stationuuid).toBe("uuid-offline");

    // Truly unsupported row stays blocked.
    expect(renderedRows[1]).toHaveClass("cursor-not-allowed");
    await fireEvent.dblClick(renderedRows[1]);
    expect(onRowDoubleClick).toHaveBeenCalledTimes(1);
  });

  it("displays offline state on RadioStationCard and RadioStationRowCard while remaining clickable (#2737)", async () => {
    const offlineStation: RadioDirectoryStation = {
      ...sampleStation,
      stationuuid: "uuid-offline-card",
      name: "Rewind Radio",
      unavailable: true,
    };
    const onCardPlay = vi.fn();
    const card = render(RadioStationCard, {
      props: {
        station: offlineStation,
        onPlay: onCardPlay,
      },
    });
    const cardEl = card.getByTestId("radio-station-card");
    expect(cardEl).toHaveClass("opacity-50");
    expect(card.getByText("Rewind Radio")).toHaveClass("line-through");
    expect(
      card.getByLabelText("Station offline — click to try connecting again"),
    ).toBeInTheDocument();
    await fireEvent.click(cardEl.querySelector("[data-card-primary]")!);
    expect(onCardPlay).toHaveBeenCalledWith(offlineStation);
    card.unmount();

    const onRowPlay = vi.fn();
    const rowCard = render(RadioStationRowCard, {
      props: {
        station: offlineStation,
        onPlay: onRowPlay,
      },
    });
    const rowCardEl = rowCard.getByTestId("radio-station-row-card");
    expect(rowCardEl).toHaveClass("opacity-50");
    expect(rowCard.getByText("Rewind Radio")).toHaveClass("line-through");
    await fireEvent.click(rowCardEl.querySelector("[data-card-primary]")!);
    expect(onRowPlay).toHaveBeenCalledWith(offlineStation);
  });
});

describe("StationListModal.svelte — keyword search (#2474)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_radio_station_list_tags") {
        return Promise.resolve({ tags: [], suggestedFromLibrary: [] });
      }
      if (cmd === "create_radio_station_list") {
        return Promise.resolve({
          id: 99,
          name: "Synthwave",
          is_queue: false,
          dynamic_enabled: true,
          dynamic_spec: "radio:search=synthwave",
          kind: "station_list",
          population_mode: "all",
          song_count: 0,
        });
      }
      return Promise.resolve(null);
    });
  });

  it("submits keyword search in RadioStationListSpec", async () => {
    const onClose = vi.fn();
    const { getByTestId, getByLabelText } = render(StationListModal, {
      props: { onClose },
    });

    const searchInput = getByLabelText("Keyword search") as HTMLInputElement;
    await fireEvent.input(searchInput, { target: { value: "synthwave" } });
    await tick();

    const form = getByTestId("station-list-modal");
    await fireEvent.submit(form);
    await tick();

    expect(mockInvoke).toHaveBeenCalledWith("create_radio_station_list", {
      name: "synthwave",
      spec: expect.objectContaining({
        search: "synthwave",
      }),
    });
  });

  it("submits selected codec in RadioStationListSpec and pre-populates codec when editing", async () => {
    radioStore.facets = {
      tags: [],
      countries: [],
      languages: [],
      codecs: [
        { name: "MP3", stationcount: 100 },
        { name: "FLAC", stationcount: 12 },
      ],
    };

    const onClose = vi.fn();
    const { getByTestId, getByLabelText } = render(StationListModal, {
      props: {
        editing: {
          id: 7,
          name: "Lossless Radio",
          spec: {
            tags: [],
            codec: "FLAC",
            order: "clickcount",
            limit: 100,
          },
        },
        onClose,
      },
    });

    const codecSelect = getByLabelText("Codec") as HTMLSelectElement;
    expect(codecSelect.value).toBe("FLAC");

    await fireEvent.change(codecSelect, { target: { value: "MP3" } });
    await tick();

    await fireEvent.submit(getByTestId("station-list-modal"));
    await tick();

    expect(mockInvoke).toHaveBeenCalledWith("update_radio_station_list", {
      playlistId: 7,
      name: "Lossless Radio",
      spec: expect.objectContaining({
        codec: "MP3",
      }),
    });
  });

  it("submits selected HLS filter in RadioStationListSpec and pre-populates when editing", async () => {
    const onClose = vi.fn();
    const { getByTestId, getByLabelText } = render(StationListModal, {
      props: {
        editing: {
          id: 9,
          name: "Direct Streams",
          spec: {
            tags: [],
            hls: false,
            order: "clickcount",
            limit: 100,
          },
        },
        onClose,
      },
    });

    const hlsSelect = getByLabelText("HLS streams") as HTMLSelectElement;
    expect(hlsSelect.value).toBe("0");

    await fireEvent.change(hlsSelect, { target: { value: "1" } });
    await tick();

    await fireEvent.submit(getByTestId("station-list-modal"));
    await tick();

    expect(mockInvoke).toHaveBeenCalledWith("update_radio_station_list", {
      playlistId: 9,
      name: "Direct Streams",
      spec: expect.objectContaining({
        hls: true,
      }),
    });
  });
});
