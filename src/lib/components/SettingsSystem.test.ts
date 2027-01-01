import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import SettingsSystem from "./SettingsSystem.svelte";
import { invoke } from "@tauri-apps/api/core";
import { prefs } from "../stores/prefs.svelte";
import { i18n } from "../stores/i18n.svelte";
import { flushSync } from "svelte";
import { mockIpc } from "../testing/mockIpc";

const platform = vi.hoisted(() => ({ isWindows: false, isLinux: false }));
vi.mock("../platform", () => ({
  get isWindows() {
    return platform.isWindows;
  },
  get isLinux() {
    return platform.isLinux;
  },
}));

mockIpc((cmd: string) => {
  if (cmd === "get_commit_hash") {
    return Promise.resolve("048f421");
  }
  if (cmd === "get_minimize_to_tray_enabled" || cmd === "get_autostart_enabled") {
    return Promise.resolve(false);
  }
  if (cmd === "get_audio_output_devices") {
    return Promise.resolve([
      {
        id: "def-1",
        name: "Speakers (Realtek Audio)",
        backend: "cpal",
        is_default: true,
        connected: true,
      },
      { id: "usb-1", name: "USB DAC", backend: "cpal", is_default: false, connected: true },
      {
        id: "def-1",
        name: "Speakers (Realtek Audio)",
        backend: "wasapi_exclusive",
        is_default: true,
        connected: true,
      },
      {
        id: "usb-1",
        name: "USB DAC",
        backend: "wasapi_exclusive",
        is_default: false,
        connected: true,
      },
      { id: "asio-1", name: "FlexASIO", backend: "asio", is_default: false, connected: true },
      {
        id: "hw:CARD=PCH,DEV=0",
        name: "HDA Intel PCH — ALC289 Analog",
        backend: "alsa",
        is_default: false,
        connected: true,
      },
      {
        id: "hw:CARD=EarPods,DEV=0",
        name: "EarPods — USB Audio",
        backend: "alsa",
        is_default: false,
        connected: true,
      },
    ]);
  }
  if (cmd === "get_audio_output_settings") {
    return Promise.resolve({ backend: "cpal", device_id: null });
  }
});

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn().mockResolvedValue("0.75.0"),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn().mockResolvedValue(null),
}));

describe("SettingsSystem.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    platform.isWindows = false;
    platform.isLinux = false;
    i18n.currentLocale = "en-CA";
  });

  it("reflects prefs.autostartEnabled and calls set_autostart_enabled on toggle", async () => {
    prefs.autostartEnabled = false;
    const { findByRole } = render(SettingsSystem);
    const toggle = await findByRole("switch", { name: "Launch at login" });
    expect(toggle).toHaveAttribute("aria-checked", "false");

    await fireEvent.click(toggle);

    expect(prefs.autostartEnabled).toBe(true);
    expect(invoke).toHaveBeenCalledWith("set_autostart_enabled", { enabled: true });
  });

  it("opens Windows Default Apps from the default player row", async () => {
    platform.isWindows = true;
    const { findByRole } = render(SettingsSystem);

    await fireEvent.click(await findByRole("button", { name: "Open Default Apps" }));

    expect(invoke).toHaveBeenCalledWith("open_default_apps_settings");
  });

  it("hides the default player row outside Windows", async () => {
    platform.isWindows = false;
    const { findByText, queryByText } = render(SettingsSystem);

    await findByText("Launch at login");
    expect(queryByText("Make Luminous the default music player")).not.toBeInTheDocument();
  });

  it("renders the audio output settings card with devices", async () => {
    platform.isWindows = true;
    const { findByText } = render(SettingsSystem);

    expect(await findByText("Audio output")).toBeInTheDocument();
    expect(
      await findByText("Speakers (Realtek Audio) (Default output device)"),
    ).toBeInTheDocument();
  });

  it("handles switching output backend and device", async () => {
    platform.isWindows = true;
    const { findByLabelText } = render(SettingsSystem);

    const backendSelect = await findByLabelText("Output mode");
    expect(backendSelect).toBeInTheDocument();

    await fireEvent.change(backendSelect, { target: { value: "asio" } });
    expect(invoke).toHaveBeenCalledWith("set_audio_output_settings", {
      settings: { backend: "asio", device_id: "asio-1" },
    });
  });

  it("keeps the chosen device when switching from shared to exclusive mode", async () => {
    platform.isWindows = true;
    const { findByLabelText, findByRole } = render(SettingsSystem);
    await findByRole("option", { name: "USB DAC" });
    prefs.audioOutputConfig = { backend: "cpal", device_id: "usb-1" };

    const backendSelect = await findByLabelText("Output mode");
    await fireEvent.change(backendSelect, { target: { value: "wasapi_exclusive" } });

    expect(invoke).toHaveBeenCalledWith("set_audio_output_settings", {
      settings: { backend: "wasapi_exclusive", device_id: "usb-1" },
    });
  });

  it("offers the system default device in exclusive mode", async () => {
    platform.isWindows = true;
    const { findByLabelText, findByRole } = render(SettingsSystem);
    await findByRole("option", { name: "USB DAC" });
    prefs.audioOutputConfig = { backend: "wasapi_exclusive", device_id: null };
    flushSync();

    const deviceSelect = (await findByLabelText("Output device")) as HTMLSelectElement;
    const labels = Array.from(deviceSelect.options).map((o) => o.textContent?.trim());
    expect(labels).toEqual([
      "Default output device",
      "Speakers (Realtek Audio) (Default output device)",
      "USB DAC",
    ]);
  });

  it("opens the ASIO control panel when requested", async () => {
    platform.isWindows = true;
    prefs.audioOutputConfig = { backend: "asio", device_id: "asio-1" };
    prefs.audioOutputDevices = [
      { id: "asio-1", name: "FlexASIO", backend: "asio", is_default: false, connected: true },
    ];
    const { findByRole } = render(SettingsSystem);

    const btn = await findByRole("button", { name: "Open driver control panel" });
    await fireEvent.click(btn);

    expect(invoke).toHaveBeenCalledWith("open_asio_control_panel", { deviceId: "asio-1" });
  });

  it("offers shared and direct ALSA output modes on Linux", async () => {
    platform.isLinux = true;
    prefs.audioOutputConfig = { backend: "cpal", device_id: null };
    const { findByLabelText } = render(SettingsSystem);

    const backendSelect = (await findByLabelText("Output mode")) as HTMLSelectElement;
    const modes = Array.from(backendSelect.options).map((o) => o.textContent?.trim());
    expect(modes).toEqual(["Shared audio (system default)", "Direct hardware (ALSA)"]);
  });

  it("takes the first hardware device when switching to direct ALSA output", async () => {
    platform.isLinux = true;
    prefs.audioOutputConfig = { backend: "cpal", device_id: null };
    const { findByLabelText, findByRole } = render(SettingsSystem);
    await findByRole("option", { name: "Speakers (Realtek Audio) (Default output device)" });

    await fireEvent.change(await findByLabelText("Output mode"), { target: { value: "alsa" } });

    expect(invoke).toHaveBeenCalledWith("set_audio_output_settings", {
      settings: { backend: "alsa", device_id: "hw:CARD=PCH,DEV=0" },
    });
  });

  it("lists hardware devices without a default entry in direct ALSA mode", async () => {
    platform.isLinux = true;
    const { findByLabelText, findByRole } = render(SettingsSystem);
    await findByRole("option", { name: "Speakers (Realtek Audio) (Default output device)" });
    prefs.audioOutputConfig = { backend: "alsa", device_id: "hw:CARD=EarPods,DEV=0" };
    flushSync();

    const deviceSelect = (await findByLabelText("Output device")) as HTMLSelectElement;
    const labels = Array.from(deviceSelect.options).map((o) => o.textContent?.trim());
    expect(labels).toEqual(["HDA Intel PCH — ALC289 Analog", "EarPods — USB Audio"]);
    expect(deviceSelect.value).toBe("hw:CARD=EarPods,DEV=0");
  });

  it("keeps an unplugged chosen device chosen and marks it disconnected", async () => {
    platform.isLinux = true;
    const { findByLabelText, findByRole } = render(SettingsSystem);
    await findByRole("option", { name: "Speakers (Realtek Audio) (Default output device)" });
    // The backend lists the chosen device under its last known name.
    prefs.audioOutputDevices = [
      {
        id: "hw:CARD=PCH,DEV=0",
        name: "HDA Intel PCH — ALC289 Analog",
        backend: "alsa",
        is_default: false,
        connected: true,
      },
      {
        id: "hw:CARD=EarPods,DEV=0",
        name: "EarPods — USB Audio",
        backend: "alsa",
        is_default: false,
        connected: false,
      },
    ];
    prefs.audioOutputConfig = { backend: "alsa", device_id: "hw:CARD=EarPods,DEV=0" };
    flushSync();

    const deviceSelect = (await findByLabelText("Output device")) as HTMLSelectElement;
    const labels = Array.from(deviceSelect.options).map((o) => o.textContent?.trim());
    expect(labels).toEqual(["HDA Intel PCH — ALC289 Analog", "EarPods — USB Audio (disconnected)"]);
    expect(deviceSelect.value).toBe("hw:CARD=EarPods,DEV=0");
  });

  it("says so when no hardware devices are found in direct ALSA mode", async () => {
    platform.isLinux = true;
    prefs.audioOutputConfig = { backend: "alsa", device_id: null };
    prefs.audioOutputDevices = [];
    const devicesAndSettings = vi.mocked(invoke).getMockImplementation();
    vi.mocked(invoke).mockImplementation((cmd: string) =>
      Promise.resolve(
        cmd === "get_audio_output_settings" ? { backend: "alsa", device_id: null } : [],
      ),
    );
    const { findByText } = render(SettingsSystem);

    expect(await findByText("No hardware audio devices found.")).toBeInTheDocument();
    vi.mocked(invoke).mockImplementation(devicesAndSettings!);
  });

  it("offers no output mode choice where there are no bit-perfect modes", async () => {
    const { findByText, queryByLabelText } = render(SettingsSystem);
    await findByText("Audio output");

    expect(queryByLabelText("Output mode")).not.toBeInTheDocument();
  });

  describe("Data storage location (#3449)", () => {
    const path = "/home/user/.local/share/luminous";
    let prevImpl: ReturnType<ReturnType<typeof vi.mocked<typeof invoke>>["getMockImplementation"]>;

    function renderWith(isPortable: boolean) {
      vi.mocked(invoke).mockImplementation((cmd: string, ...args) => {
        if (cmd === "get_data_directory_info") {
          return Promise.resolve({ path, is_portable: isPortable });
        }
        return prevImpl ? prevImpl(cmd, ...args) : Promise.resolve([]);
      });
      return render(SettingsSystem);
    }

    beforeEach(() => {
      prevImpl = vi.mocked(invoke).getMockImplementation();
    });
    afterEach(() => {
      vi.mocked(invoke).mockImplementation(prevImpl!);
    });

    it("shows the path and no mode label for a standard install", async () => {
      const { findByText, queryByText } = renderWith(false);

      expect(await findByText(path)).toBeInTheDocument();
      expect(await findByText("Copy path")).toBeInTheDocument();
      expect(queryByText("Standard mode")).not.toBeInTheDocument();
      expect(queryByText("Portable mode")).not.toBeInTheDocument();
    });

    it("labels a portable install and shows no path", async () => {
      const { findByText, queryByText } = renderWith(true);

      expect(await findByText("Portable mode")).toBeInTheDocument();
      expect(queryByText(path)).not.toBeInTheDocument();
      expect(queryByText("Copy path")).not.toBeInTheDocument();
    });
  });
});
