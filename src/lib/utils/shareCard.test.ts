import { describe, it, expect } from "vitest";
import { calculateContrastRatio } from "./colorUtils";
import {
  buildShareCardSvg,
  buildStatsShareCardSvg,
  buildLyricsShareCardSvg,
  buildMosaicCoverHtml,
  SHARE_ASPECT_RATIOS,
} from "./shareCard";

const baseOptions = {
  theme: "dark" as const,
  seed: "album-1",
  coverDataUri: null,
  title: "Test Album",
  subtitle: "Test Artist",
  metadataLine: "2024 • 10 songs • 42m",
  includeTrackList: true,
};

describe("buildShareCardSvg", () => {
  it("renders each aspect ratio at its declared pixel dimensions", () => {
    for (const ratio of SHARE_ASPECT_RATIOS) {
      const { svg, width, height } = buildShareCardSvg({ ...baseOptions, aspectRatio: ratio.id });
      expect(width).toBe(ratio.width);
      expect(height).toBe(ratio.height);
      expect(svg).toContain(`width="${ratio.width}"`);
      expect(svg).toContain(`height="${ratio.height}"`);
    }
  });

  it("escapes title/subtitle text to avoid breaking the embedded HTML", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "1:1",
      title: '<script>alert("x")</script>',
    });
    expect(svg).not.toContain("<script>alert");
    expect(svg).toContain("&lt;script&gt;");
  });

  it("draws the title logo in place of the title text when one is given (#2146)", () => {
    const logo = "data:image/png;base64,AAAA";
    for (const ratio of SHARE_ASPECT_RATIOS) {
      const { svg } = buildShareCardSvg({
        ...baseOptions,
        aspectRatio: ratio.id,
        titleLogoDataUri: logo,
      });
      expect(svg).toContain(`src="${logo}"`);
      expect(svg).toContain('alt="Test Album"');
      expect(svg).not.toContain(">Test Album</div>");
    }
  });

  it("renders the title as text without a title logo", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "1:1",
      titleLogoDataUri: null,
    });
    expect(svg).toContain(">Test Album</div>");
    expect(svg).not.toContain("<img");
  });

  it("omits the track list block when includeTrackList is false", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "1:1",
      includeTrackList: false,
      tracks: [{ number: 1, title: "Opening Track" }],
    });
    expect(svg).not.toContain("Opening Track");
  });

  it("shows a track's secondary text (e.g. artist) alongside its title, for playlist cards spanning multiple artists", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "1:1",
      tracks: [{ number: 1, title: "Opening Track", secondary: "Some Artist" }],
    });
    expect(svg).toContain("Opening Track");
    expect(svg).toContain("Some Artist");
  });

  it('puts a track\'s secondary text (artist) on its own second line instead of a "Title — Artist" run', () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "16:9",
      tracks: [{ number: 1, title: "Opening Track", secondary: "Some Artist" }],
    });
    expect(svg).toMatch(/>Opening Track<\/div><div[^>]*>Some Artist<\/div>/);
    expect(svg).not.toContain("— Some Artist");
  });

  it("keeps rows without secondary text to a single line", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "16:9",
      tracks: [{ number: 1, title: "Opening Track" }],
    });
    expect(svg).toMatch(/>Opening Track<\/div><\/div>/);
  });

  it("fits fewer two-line rows per column than single-line rows, showing +N more instead of clipping", () => {
    const withArtist = Array.from({ length: 30 }, (_, i) => ({
      number: i + 1,
      title: `Track ${i + 1}`,
      secondary: "Artist",
    }));
    const without = withArtist.map(({ secondary: _s, ...t }) => t);
    const count = (svg: string) => (svg.match(/>Track \d+</g) ?? []).length;
    const two = buildShareCardSvg({ ...baseOptions, aspectRatio: "16:9", tracks: withArtist }).svg;
    const one = buildShareCardSvg({ ...baseOptions, aspectRatio: "16:9", tracks: without }).svg;
    expect(count(two)).toBeLessThan(count(one));
    expect(two).toMatch(/\+\d+ more/);
  });

  it("caps visible tracks and shows a +N more overflow row", () => {
    const tracks = Array.from({ length: 20 }, (_, i) => ({
      number: i + 1,
      title: `Track ${i + 1}`,
    }));
    const { svg } = buildShareCardSvg({ ...baseOptions, aspectRatio: "16:9", tracks });
    expect(svg).toContain("Track 1<");
    expect(svg).toMatch(/\+\d+ more/);
  });

  it("fans a long track list out into multiple CSS columns, more on wider frames", () => {
    const tracks = Array.from({ length: 20 }, (_, i) => ({
      number: i + 1,
      title: `Track ${i + 1}`,
    }));
    const landscape = buildShareCardSvg({ ...baseOptions, aspectRatio: "16:9", tracks });
    const portrait = buildShareCardSvg({ ...baseOptions, aspectRatio: "9:16", tracks });
    expect(landscape.svg).toContain("column-count:3");
    expect(portrait.svg).toContain("column-count:2");
  });

  it("keeps a short track list to a single column", () => {
    const tracks = [{ number: 1, title: "Only Track" }];
    const { svg } = buildShareCardSvg({ ...baseOptions, aspectRatio: "16:9", tracks });
    expect(svg).toContain("column-count:1");
  });

  it("is deterministic for a given seed", () => {
    const a = buildShareCardSvg({ ...baseOptions, aspectRatio: "1:1" });
    const b = buildShareCardSvg({ ...baseOptions, aspectRatio: "1:1" });
    expect(a.svg).toBe(b.svg);
  });

  it("renders a cover mosaic (not a fanned stack) when 2+ stack covers are given on a square card", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "1:1",
      coverStackDataUris: [
        "data:image/png;base64,AAA",
        "data:image/png;base64,BBB",
        "data:image/png;base64,CCC",
      ],
    });
    expect(svg).toContain("data:image/png;base64,AAA");
    expect(svg).toContain("data:image/png;base64,BBB");
    expect(svg).toContain("data:image/png;base64,CCC");
    expect(svg).toContain("grid-template-columns:repeat(");
    expect(svg).not.toContain("rotate(5deg)");
  });

  it("falls back to a single cover when the stack has fewer than 2 entries", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "1:1",
      coverDataUri: "data:image/png;base64,SOLO",
      coverStackDataUris: ["data:image/png;base64,SOLO"],
    });
    expect(svg).toContain("data:image/png;base64,SOLO");
    expect(svg).not.toContain("rotate(5deg)");
  });

  it("renders a mosaic cover layout on horizontal aspect ratios (16:9 and 4:3)", () => {
    for (const ratio of ["16:9", "4:3"] as const) {
      const { svg } = buildShareCardSvg({
        ...baseOptions,
        aspectRatio: ratio,
        coverStackDataUris: ["data:image/png;base64,AAA", "data:image/png;base64,BBB"],
      });
      expect(svg).not.toContain("rotate(-5deg)");
      expect(svg).not.toContain("rotate(5deg)");
      expect(svg).toContain("data:image/png;base64,AAA");
      expect(svg).toContain("data:image/png;base64,BBB");
      expect(svg).toMatch(/grid-template-columns:repeat\(3, /);
    }
  });

  it("renders all 5 covers in the mosaic on horizontal frames when 5 covers are provided", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "16:9",
      coverStackDataUris: [
        "data:image/png;base64,1",
        "data:image/png;base64,2",
        "data:image/png;base64,3",
        "data:image/png;base64,4",
        "data:image/png;base64,5",
      ],
    });
    expect(svg).toContain("data:image/png;base64,1");
    expect(svg).toContain("data:image/png;base64,2");
    expect(svg).toContain("data:image/png;base64,3");
    expect(svg).toContain("data:image/png;base64,4");
    expect(svg).toContain("data:image/png;base64,5");
    expect(svg).toMatch(/grid-template-columns:repeat\(\d, /);
  });

  it("renders the mosaic across the full card width on portrait aspect ratios (9:16, 3:4)", () => {
    for (const ratio of ["9:16", "3:4"] as const) {
      const { svg } = buildShareCardSvg({
        ...baseOptions,
        aspectRatio: ratio,
        coverStackDataUris: ["data:image/png;base64,AAA", "data:image/png;base64,BBB"],
      });
      expect(svg).toContain("grid-template-columns:repeat(");
      expect(svg).not.toContain("rotate(5deg)");
    }
  });

  it("caps mosaic width on horizontal frames so adjacent text has sufficient space and is not pushed offscreen", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "16:9",
      includeTrackList: false,
      coverStackDataUris: [
        "data:image/png;base64,1",
        "data:image/png;base64,2",
        "data:image/png;base64,3",
        "data:image/png;base64,4",
      ],
    });
    const match = svg.match(/;width:([\d.]+)px;height:([\d.]+)px;border-radius/);
    expect(match).not.toBeNull();
    const mosaicWidth = Number(match![1]);
    const cardWidth = 1920;
    const cardPad = Math.round(1920 * 0.06);
    const contentGap = Math.round(1920 * 0.035);
    const availWidth = cardWidth - 2 * cardPad - contentGap;
    expect(mosaicWidth).toBeLessThanOrEqual(availWidth * 0.55);
    expect(availWidth - mosaicWidth).toBeGreaterThan(500);
  });

  it("stacks the text under the cover on 4:3, like square and portrait frames", () => {
    const stack = ["data:image/png;base64,1", "data:image/png;base64,2"];
    const rowOf = (ratio: "4:3" | "16:9") =>
      buildShareCardSvg({
        ...baseOptions,
        aspectRatio: ratio,
        includeTrackList: false,
        coverStackDataUris: stack,
      }).svg;
    expect(rowOf("4:3")).toContain("flex-direction:column;align-items:center;gap:");
    expect(rowOf("4:3")).toContain("text-align:center");
    expect(rowOf("16:9")).toContain("flex-direction:row");
  });

  function coverPixelWidth(svg: string): number {
    const match = svg.match(/width:(\d+)px;height:\d+px;object-fit:cover/);
    if (!match) throw new Error("cover image not found in svg");
    return Number(match[1]);
  }

  const withCover = { ...baseOptions, coverDataUri: "data:image/png;base64,COVER" };

  it("shrinks the cover on portrait cards with no subtitle/metadata (e.g. a minimal artist card)", () => {
    const full = buildShareCardSvg({ ...withCover, aspectRatio: "9:16", includeTrackList: false });
    const titleOnly = buildShareCardSvg({
      ...withCover,
      aspectRatio: "9:16",
      subtitle: "",
      metadataLine: "",
      includeTrackList: false,
    });
    expect(coverPixelWidth(titleOnly.svg)).toBeLessThan(coverPixelWidth(full.svg));
  });

  it("keeps the existing album (title+subtitle+metadata) cover size unchanged on portrait cards", () => {
    const { svg } = buildShareCardSvg({
      ...withCover,
      aspectRatio: "9:16",
      includeTrackList: false,
    });
    // 1080 * 0.72 * min(1.5, 1920/1080/1.33) = 1080 * 0.72 * 1.3363... rounds to 1039
    expect(coverPixelWidth(svg)).toBe(1039);
  });

  it("sizes cover to half the card width with symmetric padding on 1:1 cards so content is vertically centered", () => {
    const { svg } = buildShareCardSvg({
      ...withCover,
      aspectRatio: "1:1",
      includeTrackList: false,
    });
    // 1080 * 0.50 = 540px
    expect(coverPixelWidth(svg)).toBe(540);
    // Symmetric padding (cardPad 65px on all sides, no watermark)
    expect(svg).toContain("padding:65px;");
    expect(svg).not.toContain("LUMINOUS");
  });

  it("omits the Luminous identity from all share cards", () => {
    for (const ratio of SHARE_ASPECT_RATIOS) {
      const { svg } = buildShareCardSvg({ ...withCover, aspectRatio: ratio.id });
      expect(svg).not.toContain("LUMINOUS");
    }
  });

  it("shrinks the cover as a long track list needs more of the frame for itself", () => {
    const shortList = Array.from({ length: 10 }, (_, i) => ({
      number: i + 1,
      title: `Track ${i + 1}`,
    }));
    const longList = Array.from({ length: 50 }, (_, i) => ({
      number: i + 1,
      title: `Track ${i + 1}`,
    }));
    const short = buildShareCardSvg({
      ...withCover,
      aspectRatio: "1:1",
      tracks: shortList,
      includeTrackList: true,
    });
    const long = buildShareCardSvg({
      ...withCover,
      aspectRatio: "1:1",
      tracks: longList,
      includeTrackList: true,
    });
    expect(coverPixelWidth(long.svg)).toBeLessThan(coverPixelWidth(short.svg));
  });

  it("renders an ambient layered-ellipse gradient at 30% opacity over a base surface matching immersive view", () => {
    const { svg } = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "1:1",
      primaryColor: "#1a241b",
      backgroundColors: ["#4a6741", "#2d4427", "#8fa785", "#5c7155"],
    });
    expect(svg).toContain('fill="#1a241b"');
    expect(svg).toContain('opacity="0.30"');
    expect(svg).toContain('viewBox="0 0 600 600"');
    expect(svg).toContain('preserveAspectRatio="xMidYMid slice"');
  });

  it("uses default dark surface when primaryColor is omitted in dark theme", () => {
    const { svg } = buildShareCardSvg({ ...baseOptions, aspectRatio: "1:1", theme: "dark" });
    expect(svg).toContain('fill="#0a0b0e"');
    expect(svg).toContain('opacity="0.30"');
  });

  it("uses white surface for light theme cards", () => {
    const { svg } = buildShareCardSvg({ ...baseOptions, aspectRatio: "1:1", theme: "light" });
    expect(svg).toContain('fill="#ffffff"');
    expect(svg).toContain('opacity="0.30"');
  });
});

describe("buildStatsShareCardSvg", () => {
  const baseStatsOptions = {
    theme: "dark" as const,
    seed: "stats-7d",
    rangeLabel: "Past 7 Days",
    totalMinutesLabel: "123 minutes listened",
    sections: [
      { title: "Top Artists", items: [{ label: "Artist A", secondary: null }] },
      { title: "Top Albums", items: [{ label: "Album A", secondary: "Artist A" }] },
      { title: "Top Songs", items: [{ label: "Song A", secondary: "Artist A" }] },
      { title: "Top Genres", items: [{ label: "Rock" }] },
    ],
    clockBuckets: [
      { label: "Morning", count: 3 },
      { label: "Afternoon", count: 8 },
      { label: "Evening", count: 5 },
      { label: "Late Night", count: 1 },
    ],
  };

  it("renders each aspect ratio at its declared pixel dimensions", () => {
    for (const ratio of SHARE_ASPECT_RATIOS) {
      const { svg, width, height } = buildStatsShareCardSvg({
        ...baseStatsOptions,
        aspectRatio: ratio.id,
      });
      expect(width).toBe(ratio.width);
      expect(height).toBe(ratio.height);
      expect(svg).toContain(`width="${ratio.width}"`);
      expect(svg).toContain(`height="${ratio.height}"`);
    }
  });

  it("sizes text off whichever dimension is smaller, so a landscape frame's constrained height doesn't overflow", () => {
    const landscape = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "16:9" });
    const square = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "1:1" });
    const titleFontSize = (svg: string): number => {
      const match = svg.match(/font-size:(\d+)px;font-weight:800;color:[^;]+;text-align:center/);
      if (!match) throw new Error("title not found in svg");
      return Number(match[1]);
    };
    // 1920x1080 and 1080x1080 share the same smaller dimension (1080), so
    // sizing off that (not the 16:9 frame's much wider 1920) should produce
    // an identical title size on both.
    expect(titleFontSize(landscape.svg)).toBe(titleFontSize(square.svg));
  });

  it("includes each section's title and items, anchoring each text frame top-left", () => {
    const { svg } = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "1:1" });
    expect(svg).toContain("Top Artists");
    expect(svg).toContain("Artist A");
    expect(svg).toContain("Song A");
    expect(svg).toContain("Rock");
    expect(svg).toContain("min-width:0;flex:1;align-self:flex-start;");
  });

  it("puts a stats row's artist on its own second line; rows without one stay single-line", () => {
    const { svg } = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "16:9" });
    expect(svg).toMatch(/>Song A<\/div><div[^>]*>Artist A<\/div>/);
    expect(svg).toMatch(/>Album A<\/div><div[^>]*>Artist A<\/div>/);
    expect(svg).toMatch(/>Rock<\/div><\/div>/);
    expect(svg).not.toContain("— Artist A");
  });

  it("shrinks its content when two-line rows would otherwise overflow the frame", () => {
    const items = (secondary: string | null) =>
      Array.from({ length: 5 }, (_, i) => ({ label: `Item ${i}`, secondary }));
    const sections = (secondary: string | null) =>
      ["Top Artists", "Top Albums", "Top Songs", "Top Genres"].map((title) => ({
        title,
        items: items(secondary),
      }));
    const titleSize = (svg: string) =>
      Number(svg.match(/font-size:(\d+)px;font-weight:800;color:[^;]+;text-align:center/)![1]);
    for (const ratio of SHARE_ASPECT_RATIOS) {
      const flat = buildStatsShareCardSvg({
        ...baseStatsOptions,
        aspectRatio: ratio.id,
        sections: sections(null),
      });
      const stacked = buildStatsShareCardSvg({
        ...baseStatsOptions,
        aspectRatio: ratio.id,
        sections: sections("Artist"),
      });
      expect(titleSize(stacked.svg)).toBeLessThanOrEqual(titleSize(flat.svg));
    }
  });

  it("escapes section item text", () => {
    const { svg } = buildStatsShareCardSvg({
      ...baseStatsOptions,
      aspectRatio: "1:1",
      sections: [{ title: "Top Artists", items: [{ label: '<script>alert("x")</script>' }] }],
    });
    expect(svg).not.toContain("<script>alert");
    expect(svg).toContain("&lt;script&gt;");
  });

  it("is deterministic for a given seed", () => {
    const a = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "1:1" });
    const b = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "1:1" });
    expect(a.svg).toBe(b.svg);
  });

  it("renders a section's cover mosaic when given covers, and omits it otherwise", () => {
    const { svg } = buildStatsShareCardSvg({
      ...baseStatsOptions,
      aspectRatio: "1:1",
      sections: [
        {
          title: "Top Artists",
          items: [{ label: "Artist A" }],
          coverStackDataUris: ["data:image/png;base64,AAA", "data:image/png;base64,BBB"],
        },
        { title: "Top Genres", items: [{ label: "Rock" }] },
      ],
    });
    expect(svg).toContain("data:image/png;base64,AAA");
    expect(svg).toContain("data:image/png;base64,BBB");
    expect(svg).toContain("grid-template-columns:repeat(");
  });

  it("renders a mosaic cover for sections on horizontal aspect ratios (16:9 and 4:3)", () => {
    for (const ratio of ["16:9", "4:3"] as const) {
      const { svg } = buildStatsShareCardSvg({
        ...baseStatsOptions,
        aspectRatio: ratio,
        sections: [
          {
            title: "Top Artists",
            items: [{ label: "Artist A" }],
            coverStackDataUris: ["data:image/png;base64,AAA", "data:image/png;base64,BBB"],
          },
        ],
      });
      expect(svg).not.toContain("rotate(-5deg)");
      expect(svg).not.toContain("rotate(5deg)");
      expect(svg).toContain("data:image/png;base64,AAA");
      expect(svg).toContain("data:image/png;base64,BBB");
      expect(svg).toMatch(/grid-template-columns:repeat\(3, /);
    }
  });

  it("renders a section mosaic (not a fanned stack) on portrait/square aspect ratios (1:1, 9:16, 3:4)", () => {
    for (const ratio of ["1:1", "9:16", "3:4"] as const) {
      const { svg } = buildStatsShareCardSvg({
        ...baseStatsOptions,
        aspectRatio: ratio,
        sections: [
          {
            title: "Top Artists",
            items: [{ label: "Artist A" }],
            coverStackDataUris: ["data:image/png;base64,AAA", "data:image/png;base64,BBB"],
          },
        ],
      });
      expect(svg).toContain("grid-template-columns:repeat(");
      expect(svg).not.toContain("rotate(-5deg)");
    }
  });

  it("stacks the sections in one column on a 9:16 stats card", () => {
    const { svg } = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "9:16" });
    expect(svg).toContain("grid-template-columns:repeat(1, 1fr)");
    const square = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "1:1" });
    expect(square.svg).toContain("grid-template-columns:repeat(2, 1fr)");
  });

  it("renders 5 covers in a section mosaic on horizontal aspect ratios", () => {
    const { svg } = buildStatsShareCardSvg({
      ...baseStatsOptions,
      aspectRatio: "16:9",
      sections: [
        {
          title: "Top Artists",
          items: [{ label: "Artist 1" }],
          coverStackDataUris: [
            "data:image/png;base64,1",
            "data:image/png;base64,2",
            "data:image/png;base64,3",
            "data:image/png;base64,4",
            "data:image/png;base64,5",
          ],
        },
      ],
    });
    expect(svg).toContain("data:image/png;base64,1");
    expect(svg).toContain("data:image/png;base64,5");
    expect(svg).toMatch(/grid-template-columns:repeat\(\d, /);
  });

  it("renders an ambient layered-ellipse gradient at 30% opacity over a base surface on stats cards", () => {
    const { svg } = buildStatsShareCardSvg({
      ...baseStatsOptions,
      aspectRatio: "1:1",
      primaryColor: "#20252b",
    });
    expect(svg).toContain('fill="#20252b"');
    expect(svg).toContain('opacity="0.30"');
    expect(svg).toContain('viewBox="0 0 600 600"');
    expect(svg).toContain('preserveAspectRatio="xMidYMid slice"');
  });

  it("renders matching square 5x5 mosaics across all four sections on 2-column ratios", () => {
    const covers = Array.from({ length: 10 }, (_, i) => `data:image/png;base64,C${i}`);
    const mkItems = (secondary: string | null) =>
      Array.from({ length: 5 }, (_, i) => ({ label: `Item ${i + 1}`, secondary }));

    for (const ratio of ["4:3", "1:1", "3:4", "16:9"] as const) {
      const { svg } = buildStatsShareCardSvg({
        ...baseStatsOptions,
        aspectRatio: ratio,
        sections: [
          { title: "Top Artists", items: mkItems(null), coverStackDataUris: covers },
          { title: "Top Albums", items: mkItems("Artist"), coverStackDataUris: covers },
          { title: "Top Songs", items: mkItems("Artist"), coverStackDataUris: covers },
          { title: "Top Genres", items: mkItems(null), coverStackDataUris: covers },
        ],
      });
      const grids = [
        ...svg.matchAll(
          /grid-template-columns:repeat\((\d+), [\d.]+px\);grid-template-rows:repeat\((\d+), [\d.]+px\);[^"]*width:([\d.]+)px;height:([\d.]+)px/g,
        ),
      ];
      expect(grids).toHaveLength(4);
      for (const g of grids) {
        expect(g[1]).toBe("5");
        expect(g[2]).toBe("5");
        expect(g[3]).toBe(g[4]);
      }
      // Every section in the 2x2 grid gets the exact same mosaic size.
      expect(new Set(grids.map((g) => `${g[3]}x${g[4]}`)).size).toBe(1);
    }
  });

  it("renders square 5x5 mosaics for every section on 9:16", () => {
    const covers = Array.from({ length: 10 }, (_, i) => `data:image/png;base64,C${i}`);
    const mkItems = (secondary: string | null) =>
      Array.from({ length: 5 }, (_, i) => ({ label: `Item ${i + 1}`, secondary }));

    const { svg } = buildStatsShareCardSvg({
      ...baseStatsOptions,
      aspectRatio: "9:16",
      sections: [
        { title: "Top Artists", items: mkItems(null), coverStackDataUris: covers },
        { title: "Top Albums", items: mkItems("Artist"), coverStackDataUris: covers },
        { title: "Top Songs", items: mkItems("Artist"), coverStackDataUris: covers },
        { title: "Top Genres", items: mkItems(null), coverStackDataUris: covers },
      ],
    });
    const grids = [
      ...svg.matchAll(
        /grid-template-columns:repeat\((\d+), [\d.]+px\);grid-template-rows:repeat\((\d+), [\d.]+px\);[^"]*width:([\d.]+)px;height:([\d.]+)px/g,
      ),
    ];
    expect(grids).toHaveLength(4);
    for (const g of grids) {
      expect(g[1]).toBe("5");
      expect(g[2]).toBe("5");
      expect(g[3]).toBe(g[4]);
    }
  });

  it("omits the Time of Day bars when clockBuckets is empty", () => {
    const withClock = buildStatsShareCardSvg({ ...baseStatsOptions, aspectRatio: "4:3" });
    expect(withClock.svg).toContain("Morning");
    expect(withClock.svg).toContain("Late Night");

    const withoutClock = buildStatsShareCardSvg({
      ...baseStatsOptions,
      aspectRatio: "4:3",
      clockBuckets: [],
    });
    expect(withoutClock.svg).not.toContain("Morning");
    expect(withoutClock.svg).not.toContain("Late Night");
  });
});

describe("share card proportional bars (#1475)", () => {
  it("draws a bar behind track rows that carry a percent, and none otherwise", () => {
    const withBars = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "4:3",
      includeTrackList: true,
      coverDataUri: null,
      tracks: [
        { number: 1, title: "Pop", percent: 100 },
        { number: 2, title: "Rock", percent: 40 },
      ],
    });
    expect(withBars.svg).toContain(
      "linear-gradient(90deg,rgba(255,255,255,0.16) 40%,transparent 40%)",
    );
    const without = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "4:3",
      includeTrackList: true,
      coverDataUri: null,
      tracks: [{ number: 1, title: "Pop" }],
    });
    expect(without.svg).not.toContain("linear-gradient(90deg,rgba");
  });
});

describe("buildMosaicCoverHtml", () => {
  it("returns empty string when no covers are provided", () => {
    expect(buildMosaicCoverHtml(null, [], 100)).toBe("");
  });

  it("letterboxes contain covers (station logos) and crops the rest (#2479)", () => {
    const fitOf = (html: string, src: string) =>
      new RegExp(`src="${src}" style="[^"]*object-fit:(\\w+)`).exec(html)?.[1];
    const mosaic = buildMosaicCoverHtml(
      null,
      [{ uri: "data:logo", contain: true }, "data:album", { uri: "data:wide", contain: true }],
      100,
    );
    expect(fitOf(mosaic, "data:logo")).toBe("contain");
    expect(fitOf(mosaic, "data:album")).toBe("cover");
    expect(fitOf(mosaic, "data:wide")).toBe("contain");

    const single = buildMosaicCoverHtml({ uri: "data:logo", contain: true }, null, 100);
    expect(fitOf(single, "data:logo")).toBe("contain");

    const stacked = buildShareCardSvg({
      ...baseOptions,
      aspectRatio: "9:16",
      coverStackDataUris: [{ uri: "data:logo", contain: true }, "data:album"],
    }).svg;
    expect(fitOf(stacked, "data:logo")).toBe("contain");
  });

  it("falls back to a single image for 1 cover", () => {
    const html = buildMosaicCoverHtml("data:image/png;base64,ONE", null, 100);
    expect(html).toContain('src="data:image/png;base64,ONE"');
    expect(html).toContain("width:100px;height:100px");
    expect(html).not.toContain("grid-template-columns");
  });

  it("renders 1 full tile + 1 quarter tile for 2 covers (1 quarter column)", () => {
    const html = buildMosaicCoverHtml(
      null,
      ["data:image/png;base64,1", "data:image/png;base64,2"],
      100,
    );
    expect(html).toContain("grid-template-columns:repeat(3, 49px)");
    expect(html).toContain("width:151px;height:100px");
    expect(html).toContain('src="data:image/png;base64,1"');
    expect(html).toContain('src="data:image/png;base64,2"');
  });

  it("renders 1 full tile + 2 stacked quarter tiles for 3 covers (1 quarter column)", () => {
    const html = buildMosaicCoverHtml(
      null,
      ["data:image/png;base64,1", "data:image/png;base64,2", "data:image/png;base64,3"],
      100,
    );
    expect(html).toContain("grid-template-columns:repeat(3, 49px)");
    expect(html).toContain("width:151px;height:100px");
    expect(html).toContain('src="data:image/png;base64,1"');
    expect(html).toContain('src="data:image/png;base64,2"');
    expect(html).toContain('src="data:image/png;base64,3"');
  });

  it("renders 1 full tile + 3 quarter tiles for 4 covers (2 quarter columns)", () => {
    const html = buildMosaicCoverHtml(
      null,
      [
        "data:image/png;base64,1",
        "data:image/png;base64,2",
        "data:image/png;base64,3",
        "data:image/png;base64,4",
      ],
      100,
    );
    expect(html).toContain("grid-template-columns:repeat(4, 49px)");
    expect(html).toContain("width:202px;height:100px");
  });

  it("renders 1 full tile + 4 quarter tiles for 5 covers (2 quarter columns)", () => {
    const html = buildMosaicCoverHtml(
      null,
      [
        "data:image/png;base64,1",
        "data:image/png;base64,2",
        "data:image/png;base64,3",
        "data:image/png;base64,4",
        "data:image/png;base64,5",
      ],
      100,
    );
    expect(html).toContain("grid-template-columns:repeat(4, 49px)");
    expect(html).toContain("width:202px;height:100px");
    expect(html).toContain('src="data:image/png;base64,5"');
  });

  it("gives every tile an explicit square pixel size so non-square art can't stretch its track", () => {
    const html = buildMosaicCoverHtml(
      null,
      [
        "data:image/png;base64,1",
        "data:image/png;base64,2",
        "data:image/png;base64,3",
        "data:image/png;base64,4",
      ],
      100,
    );
    expect(html).not.toMatch(/\dfr\b/);
    const sizes = [...html.matchAll(/<img [^>]*style="width:([\d.]+)px;height:([\d.]+)px/g)].map(
      (m) => [m[1], m[2]],
    );
    expect(sizes).toEqual([
      ["100", "100"],
      ["49", "49"],
      ["49", "49"],
      ["49", "49"],
    ]);
  });

  it("caps the mosaic at 5 covers when more are supplied", () => {
    const html = buildMosaicCoverHtml(
      null,
      [
        "data:image/png;base64,1",
        "data:image/png;base64,2",
        "data:image/png;base64,3",
        "data:image/png;base64,4",
        "data:image/png;base64,5",
        "data:image/png;base64,6",
      ],
      100,
    );
    expect(html).toContain('src="data:image/png;base64,5"');
    expect(html).not.toContain('src="data:image/png;base64,6"');
  });

  it("fit mode grows a third row and more columns to fill the box, never overflowing it (#1496)", () => {
    const uris = Array.from({ length: 8 }, (_, i) => `data:image/png;base64,${i + 1}`);
    const html = buildMosaicCoverHtml(null, uris, 400, 400, { width: 600, height: 400 });
    expect(html).toMatch(/grid-template-rows:repeat\([34], /);
    for (const uri of uris) expect(html).toContain(`src="${uri}"`);
    const [, w, h] = html
      .match(/;width:([\d.]+)px;height:([\d.]+)px;border-radius/)!
      .map(Number) as number[];
    expect(w).toBeLessThanOrEqual(600);
    expect(h).toBeLessThanOrEqual(400);
  });

  it("fit mode shows no more than the available covers", () => {
    const uris = ["data:image/png;base64,1", "data:image/png;base64,2", "data:image/png;base64,3"];
    const html = buildMosaicCoverHtml(null, uris, 400, 400, { width: 900, height: 400 });
    expect(html.match(/<img /g)?.length).toBe(3);
  });

  it("uses drop-shadow and synchronously-decoded images so WebKitGTK renders covers correctly", () => {
    const uris = ["data:image/png;base64,1", "data:image/png;base64,2", "data:image/png;base64,3"];
    for (const html of [
      buildMosaicCoverHtml("data:image/png;base64,ONE", null, 100),
      buildMosaicCoverHtml(null, uris, 100),
    ]) {
      expect(html).not.toContain("box-shadow");
      expect(html).toContain("drop-shadow(");
      const imgs = html.match(/<img /g)?.length ?? 0;
      expect(html.match(/<img decoding="sync" /g)?.length).toBe(imgs);
    }
  });
});

describe("buildLyricsShareCardSvg", () => {
  const lyricsOptions = {
    theme: "dark" as const,
    seed: "song-1",
    coverDataUri: "data:image/png;base64,AAAA",
    title: "Test Song",
    subtitle: "Test Artist",
    lines: ["First line", "Second line"],
  };
  const lyricFontSize = (svg: string) =>
    Number(/font-size:(\d+)px;line-height:1\.22/.exec(svg)?.[1]);

  it("renders each aspect ratio at its declared size, with every line, the cover and attribution", () => {
    for (const ratio of SHARE_ASPECT_RATIOS) {
      const { svg, width, height } = buildLyricsShareCardSvg({
        ...lyricsOptions,
        aspectRatio: ratio.id,
      });
      expect([width, height]).toEqual([ratio.width, ratio.height]);
      expect(svg).toContain(">First line</div>");
      expect(svg).toContain(">Second line</div>");
      expect(svg).toContain(`src="${lyricsOptions.coverDataUri}"`);
      expect(svg).toContain(">Test Song</div>");
      expect(svg).toContain(">Test Artist</div>");
    }
  });

  it("escapes lyric text and lays each line out in its own direction", () => {
    const { svg } = buildLyricsShareCardSvg({
      ...lyricsOptions,
      aspectRatio: "1:1",
      lines: ["<b>bold</b> & co"],
    });
    expect(svg).toContain("&lt;b&gt;bold&lt;/b&gt; &amp; co");
    expect(svg).toContain('<div dir="auto"');
  });

  it("shrinks the type for a longer excerpt so it stays inside the frame", () => {
    const short = buildLyricsShareCardSvg({ ...lyricsOptions, aspectRatio: "16:9", lines: ["Hi"] });
    const long = buildLyricsShareCardSvg({
      ...lyricsOptions,
      aspectRatio: "16:9",
      lines: Array.from({ length: 5 }, () => "A rather long lyric line that wraps across the card"),
    });
    expect(lyricFontSize(long.svg)).toBeLessThan(lyricFontSize(short.svg));
  });

  it("allows for whole-word wrapping when long words leave rows part empty (#3449)", () => {
    const font = (line: string) =>
      lyricFontSize(
        buildLyricsShareCardSvg({ ...lyricsOptions, aspectRatio: "3:4", lines: [line, line] }).svg,
      );
    // As many characters each, but only the short words fill their rows.
    const longWords = "incomprehensibilities ".repeat(5).trim();
    const shortWords = "in my own way ".repeat(8).slice(0, longWords.length);

    expect(font(longWords)).toBeLessThan(font(shortWords));
  });

  it("sets up to five lines in Black and longer excerpts in Bold", () => {
    const weight = (n: number) =>
      /font-weight:(\d+);color:[^;]+;overflow-wrap/.exec(
        buildLyricsShareCardSvg({
          ...lyricsOptions,
          aspectRatio: "1:1",
          lines: Array.from({ length: n }, (_, i) => `Line ${i}`),
        }).svg,
      )?.[1];
    expect(weight(1)).toBe("900");
    expect(weight(5)).toBe("900");
    expect(weight(6)).toBe("700");
    expect(weight(10)).toBe("700");
  });

  it("darkens a light cover colour behind a dark card's white text", () => {
    const { svg } = buildLyricsShareCardSvg({
      ...lyricsOptions,
      aspectRatio: "1:1",
      primaryColor: "#dfdfdf",
    });
    const base = /<rect x="0" y="0" width="1080" height="1080" fill="(#[0-9a-f]{6})"/.exec(
      svg,
    )?.[1];
    expect(base).toBeDefined();
    expect(calculateContrastRatio(base!, "#f5f6f8")).toBeGreaterThanOrEqual(12);
  });

  it("omits the cover when there is none", () => {
    const { svg } = buildLyricsShareCardSvg({
      ...lyricsOptions,
      aspectRatio: "1:1",
      coverDataUri: null,
    });
    expect(svg).not.toContain("<img");
  });
});
