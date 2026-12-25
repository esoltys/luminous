import { invoke, type InvokeArgs } from "@tauri-apps/api/core";
import { vi } from "vitest";
import { ipcFixture } from "./tauriFixtures";

/**
 * Answers `invoke()` for a test. `reply` covers only the commands the test
 * cares about; returning `undefined` leaves a command to the shared fixtures,
 * so the stores a component pulls in still start up against a working backend.
 *
 * Use this instead of mocking `@tauri-apps/api/core` in a test file, which
 * drops the fixtures. `vitest.setup.ts` already mocks that module.
 */
export function mockIpc(reply: (cmd: string, args?: any) => unknown): void {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: InvokeArgs) => {
    const answer = await reply(cmd, args);
    return answer !== undefined ? answer : (ipcFixture(cmd, args) ?? null);
  });
}
