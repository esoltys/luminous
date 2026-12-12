import { describe, it, expect } from "vitest";
import { parseLrc } from "./lrc";

describe("parseLrc", () => {
  it("parses standard single-timestamp LRC lines", () => {
    const lrc = ["[00:05.50] First line", "[00:10.00] Second line", "[01:00.25] Third line"].join(
      "\n",
    );

    const result = parseLrc(lrc);
    expect(result.fileOffsetMs).toBe(0);
    expect(result.lines).toHaveLength(3);
    expect(result.lines[0]).toEqual({ timeMs: 5500, text: "First line" });
    expect(result.lines[1]).toEqual({ timeMs: 10000, text: "Second line" });
    expect(result.lines[2]).toEqual({ timeMs: 60250, text: "Third line" });
  });

  it("parses multiple timestamps per line and sorts by time", () => {
    const lrc = "[00:10.00][00:25.00] Repeated chorus line";
    const result = parseLrc(lrc);
    expect(result.lines).toHaveLength(2);
    expect(result.lines[0]).toEqual({ timeMs: 10000, text: "Repeated chorus line" });
    expect(result.lines[1]).toEqual({ timeMs: 25000, text: "Repeated chorus line" });
  });

  it("parses Enhanced LRC word-by-word timing tags and strips literal tags from line text", () => {
    const lrc =
      "[00:12.00]<00:12.00>Hello <00:12.50>world <00:13.00>how <00:13.50>are <00:14.00>you";
    const result = parseLrc(lrc);
    expect(result.lines).toHaveLength(1);
    const line = result.lines[0];
    expect(line.timeMs).toBe(12000);
    expect(line.text).toBe("Hello world how are you");
    expect(line.words).toBeDefined();
    expect(line.words).toEqual([
      { timeMs: 12000, text: "Hello " },
      { timeMs: 12500, text: "world " },
      { timeMs: 13000, text: "how " },
      { timeMs: 13500, text: "are " },
      { timeMs: 14000, text: "you" },
    ]);
  });

  it("handles word tags when the first word does not have an explicit leading tag", () => {
    const lrc = "[00:10.00]Start <00:10.80>finish";
    const result = parseLrc(lrc);
    expect(result.lines).toHaveLength(1);
    const line = result.lines[0];
    expect(line.text).toBe("Start finish");
    expect(line.words).toEqual([
      { timeMs: 10000, text: "Start " },
      { timeMs: 10800, text: "finish" },
    ]);
  });

  it("applies file [offset:±ms] header (positive makes lyrics appear earlier)", () => {
    const lrc = ["[offset:500]", "[00:10.00] Lyrics line"].join("\n");

    const result = parseLrc(lrc);
    expect(result.fileOffsetMs).toBe(500);
    // 10000ms - 500ms = 9500ms
    expect(result.lines[0].timeMs).toBe(9500);
  });

  it("applies negative file [offset:±ms] header (negative makes lyrics appear later)", () => {
    const lrc = ["[offset:-300]", "[00:10.00] Lyrics line"].join("\n");

    const result = parseLrc(lrc);
    expect(result.fileOffsetMs).toBe(-300);
    // 10000ms - (-300ms) = 10300ms
    expect(result.lines[0].timeMs).toBe(10300);
  });

  it("applies user timing offset on top of file offset", () => {
    const lrc = ["[offset:200]", "[00:10.00]<00:10.00>Word1 <00:11.00>Word2"].join("\n");

    // File offset = +200ms, user offset = +500ms => total offset = +700ms
    const result = parseLrc(lrc, 500);
    expect(result.fileOffsetMs).toBe(200);
    expect(result.lines[0].timeMs).toBe(9300); // 10000 - 700
    expect(result.lines[0].words).toEqual([
      { timeMs: 9300, text: "Word1 " },
      { timeMs: 10300, text: "Word2" },
    ]);
  });

  it("segments unbroken Chinese, Japanese, and Thai word cues using Intl.Segmenter", () => {
    const lrc = "[00:05.00]<00:05.00>こんにちは世界<00:09.00>";
    const result = parseLrc(lrc);
    expect(result.lines).toHaveLength(1);
    const line = result.lines[0];
    expect(line.text).toBe("こんにちは世界");
    expect(line.words).toBeDefined();
    expect(line.words!.length).toBeGreaterThan(1);
    expect(line.words!.map((w) => w.text)).toEqual(["こんにちは", "世界"]);
    expect(line.words![0].timeMs).toBe(5000);
    expect(line.words![1].timeMs).toBeGreaterThan(5000);
  });

  it("handles empty strings and plain text gracefully", () => {
    expect(parseLrc("")).toEqual({ lines: [], fileOffsetMs: 0 });
    expect(parseLrc("[synced:false]\nJust plain text")).toEqual({ lines: [], fileOffsetMs: 0 });
    expect(parseLrc("No timestamps here at all")).toEqual({ lines: [], fileOffsetMs: 0 });
  });

  it("sets endMs from a trailing word tag and inserts a blank break line for a 4s+ gap", () => {
    const lrc = [
      "[01:02.10]<01:02.10>so <01:02.60>long<01:04.90>",
      "[01:08.90]<01:08.90>back <01:09.40>again",
    ].join("\n");

    const result = parseLrc(lrc);
    expect(result.lines).toHaveLength(3);
    expect(result.lines[0].endMs).toBe(64900);
    expect(result.lines[1]).toEqual({ timeMs: 64900, text: "" });
    expect(result.lines[2].timeMs).toBe(68900);
  });

  it("does not insert a break when the gap is under 4s or when endMs is unknown", () => {
    const shortGap = [
      "[00:10.00]<00:10.00>short <00:10.50>line<00:12.00>",
      "[00:15.99]<00:15.99>next",
    ].join("\n");
    expect(parseLrc(shortGap).lines.map((l) => l.text)).toEqual(["short line", "next"]);

    const lineSynced = ["[00:10.00] Line one", "[00:40.00] Line two"].join("\n");
    const lineSyncedResult = parseLrc(lineSynced);
    expect(lineSyncedResult.lines).toHaveLength(2);
    expect(lineSyncedResult.lines[0].endMs).toBeUndefined();
  });

  it("does not insert a duplicate break when the source already has a blank line in the gap", () => {
    const lrc = [
      "[00:10.00]<00:10.00>singing<00:12.00>",
      "[00:13.00]",
      "[00:25.00]<00:25.00>resumes",
    ].join("\n");

    const result = parseLrc(lrc);
    expect(result.lines.map((l) => [l.timeMs, l.text])).toEqual([
      [10000, "singing"],
      [13000, ""],
      [25000, "resumes"],
    ]);
  });

  it("does not insert a break at the line's own start time", () => {
    const lrc = ["[00:10.00]<00:10.00>word<00:10.00>", "[00:20.00]<00:20.00>next"].join("\n");

    const result = parseLrc(lrc);
    expect(result.lines.map((l) => l.text)).toEqual(["word", "next"]);
  });

  it("carries endMs onto each copy of a repeated-timestamp line", () => {
    const lrc = [
      "[00:10.00][00:50.00]<00:10.00>chorus <00:11.00>end<00:12.00>",
      "[00:20.00]<00:20.00>verse",
      "[01:00.00]<01:00.00>outro",
    ].join("\n");

    const result = parseLrc(lrc);
    expect(result.lines.map((l) => [l.timeMs, l.text, l.endMs])).toEqual([
      [10000, "chorus end", 12000],
      [12000, "", undefined],
      [20000, "verse", undefined],
      [50000, "chorus end", 52000],
      [52000, "", undefined],
      [60000, "outro", undefined],
    ]);
  });

  it("applies file and user offsets to endMs like word times", () => {
    const lrc = [
      "[offset:200]",
      "[00:10.00]<00:10.00>word<00:12.00>",
      "[00:16.00]<00:16.00>next",
    ].join("\n");

    const result = parseLrc(lrc, 500);
    // Total offset = +700ms: endMs = 12000 - 700 = 11300, next = 16000 - 700 = 15300 (gap = 4000ms)
    expect(result.lines[0].endMs).toBe(11300);
    expect(result.lines[1]).toEqual({ timeMs: 11300, text: "" });
    expect(result.lines[2].timeMs).toBe(15300);
  });
});
