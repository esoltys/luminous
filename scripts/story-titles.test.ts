// @vitest-environment node
import { expect, it } from "vitest";
import { globSync, readFileSync } from "node:fs";
import config from "../.storybook/main";

// The sidebar order in .storybook/main.ts is also the list of groups. A nested
// array orders the components inside the group before it.
const groups = (
  config as unknown as { storySorts: { order: (string | string[])[] }[] }
).storySorts[0].order.filter((entry) => typeof entry === "string");

it("files every story under one of the sidebar groups, one level deep", () => {
  const files = globSync("src/**/*.stories.svelte");
  expect(files.length).toBeGreaterThan(0);

  const misfiled = files.flatMap((file) => {
    const title = /defineMeta\(\{\s*title: "([^"]*)"/.exec(readFileSync(file, "utf8"))?.[1];
    const [group, component, ...rest] = title?.split("/") ?? [];
    return groups.includes(group) && component && rest.length === 0 ? [] : [`${file}: ${title}`];
  });

  expect(misfiled).toEqual([]);
});
