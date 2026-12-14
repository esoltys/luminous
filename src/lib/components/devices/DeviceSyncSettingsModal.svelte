<!--
  @component
  A device's Sync settings (#2896): its saved profile, the settings that are set once and rarely
  changed. Conversion and album art, the folder layout and playlist files, and the space to keep
  free, one `SettingsRow` each. A view of a profile the Sync tab owns: every change goes through `edit`, which
  saves it, so closing the modal straight after an edit never drops it.
-->
<script lang="ts">
  import { SlidersHorizontalIcon } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { STORAGE_GB } from "../../utils/formatters";
  import { FORMAT_LABELS } from "../../utils/devices";
  import type {
    ConvertMode,
    DeviceProfile,
    TargetFormat,
    TranscodeCapabilities,
  } from "../../types";
  import Input from "../Input.svelte";
  import Select from "../Select.svelte";
  import TemplateInput from "../TemplateInput.svelte";
  import SettingsDetailModal from "../SettingsDetailModal.svelte";
  import SettingsRow from "../SettingsRow.svelte";
  import type { SettingsCardStatus } from "../settingsCards";

  let {
    device,
    profile,
    status,
    warning,
    formats,
    examplePath,
    edit,
    onClose,
  }: {
    /** The device's shown name. */
    device: string;
    /** The profile as edited, including edits not saved yet. */
    profile: DeviceProfile;
    status: SettingsCardStatus;
    /** The conversion warning (`conversionWarning`), or null. */
    warning: string | null;
    /** What this computer can convert to. */
    formats: TranscodeCapabilities["formats"];
    /** Where an example song lands on the device under this profile; null while it loads. */
    examplePath: string | null;
    /** Applies a change to the profile and saves it. */
    edit: (change: (profile: DeviceProfile) => void) => void;
    onClose: () => void;
  } = $props();

  const CONVERT_MODES: ConvertMode[] = ["unsupported", "saveSpace", "never"];
  const ART_SIZES = [null, 1000, 500, 300];
  // The compact pill dropdown of the other settings rows (Settings → General).
  const SELECT_CLASS =
    "max-w-full bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium";

  const converting = $derived(profile.convert.mode !== "never");
  const bitrates = $derived(
    formats.find((f) => f.format === profile.convert.format)?.bitratesKbps ?? [],
  );
  const convertHint = $derived(
    warning ??
      i18n.t(converting ? "devices.convertCacheHint" : "devices.convertNeverHint", { device }),
  );
  const playlistFolder = $derived(`/${profile.playlistsPath.replace(/^[/\\]+/, "")}`);
  const reserveGb = $derived(Math.round((profile.reserveBytes / STORAGE_GB) * 10) / 10);
</script>

<SettingsDetailModal title={i18n.t("devices.syncSettings")} {status} {onClose}>
  {#snippet icon()}
    <SlidersHorizontalIcon class="w-5 h-5 text-brand-accent-text" aria-hidden="true" />
  {/snippet}

  <div class="flex flex-col gap-5">
    <SettingsRow
      label={i18n.t("devices.convert")}
      for="convert-mode"
      hint={convertHint}
      warn={!!warning}
    >
      <Select
        id="convert-mode"
        value={profile.convert.mode}
        onchange={(e) => edit((p) => (p.convert.mode = e.currentTarget.value as ConvertMode))}
        class={SELECT_CLASS}
      >
        {#each CONVERT_MODES as mode (mode)}
          <option value={mode}>{i18n.t(`devices.convertMode.${mode}`, { device })}</option>
        {/each}
      </Select>
    </SettingsRow>

    {#if converting}
      <!-- The label names the format; the bitrate dropdown carries its own name. -->
      <SettingsRow label={i18n.t("devices.convertTo")} for="convert-format">
        <Select
          id="convert-format"
          value={profile.convert.format}
          onchange={(e) =>
            edit((p) => {
              p.convert.format = e.currentTarget.value as TargetFormat;
              const offered =
                formats.find((f) => f.format === p.convert.format)?.bitratesKbps ?? [];
              if (offered.length > 0 && !offered.includes(p.convert.bitrateKbps))
                p.convert.bitrateKbps = offered[offered.length - 1];
            })}
          class={SELECT_CLASS}
        >
          {#each formats as f (f.format)}
            <option value={f.format}>{FORMAT_LABELS[f.format]}</option>
          {/each}
        </Select>
        <Select
          value={String(profile.convert.bitrateKbps)}
          ariaLabel={i18n.t("devices.convertBitrate")}
          onchange={(e) => edit((p) => (p.convert.bitrateKbps = Number(e.currentTarget.value)))}
          class={SELECT_CLASS}
        >
          {#each bitrates as kbps (kbps)}
            <option value={String(kbps)}>{kbps} kbps</option>
          {/each}
        </Select>
      </SettingsRow>
    {/if}

    <SettingsRow label={i18n.t("devices.artSize")} for="art-size">
      <Select
        id="art-size"
        value={String(profile.convert.maxArtPx ?? "")}
        onchange={(e) =>
          edit(
            (p) =>
              (p.convert.maxArtPx = e.currentTarget.value ? Number(e.currentTarget.value) : null),
          )}
        class={SELECT_CLASS}
      >
        {#each ART_SIZES as px (px ?? "keep")}
          <option value={String(px ?? "")}>
            {px === null ? i18n.t("devices.artKeep") : i18n.t("devices.artPx", { px })}
          </option>
        {/each}
      </Select>
    </SettingsRow>

    <hr class="border-brand-border/40" />

    <!-- The template needs the full width, so it sits under its label rather than beside it. -->
    <div class="flex flex-col gap-2">
      <div class="flex flex-col gap-0.5 min-w-0">
        <label for="device-folder-template" class="text-sm font-medium text-brand-text-primary">
          {i18n.t("devices.foldersOnDevice")}
        </label>
        {#if examplePath}
          <p class="text-xs text-brand-text-secondary break-all">{examplePath}</p>
        {/if}
      </div>
      <TemplateInput
        id="device-folder-template"
        value={profile.layout.folderTemplate}
        onchange={(v) => edit((p) => (p.layout.folderTemplate = v))}
      />
    </div>

    <SettingsRow label={i18n.t("devices.playlistFiles")} for="playlist-files">
      <Select
        id="playlist-files"
        value={profile.layout.playlistFormat}
        onchange={(e) =>
          edit(
            (p) =>
              (p.layout.playlistFormat = e.currentTarget
                .value as DeviceProfile["layout"]["playlistFormat"]),
          )}
        class={SELECT_CLASS}
      >
        {#each ["m3u8", "m3uAscii", "pls", "none"] as const as format (format)}
          <option value={format}>
            {i18n.t(`devices.playlistFormat.${format}`, { folder: playlistFolder })}
          </option>
        {/each}
      </Select>
    </SettingsRow>

    {#if profile.layout.playlistFormat !== "none"}
      <SettingsRow label={i18n.t("devices.pathSeparator")} for="path-separator">
        <Select
          id="path-separator"
          value={profile.layout.pathSeparator}
          onchange={(e) =>
            edit(
              (p) =>
                (p.layout.pathSeparator = e.currentTarget
                  .value as DeviceProfile["layout"]["pathSeparator"]),
            )}
          class={SELECT_CLASS}
        >
          <option value="slash">{i18n.t("devices.separatorSlash")}</option>
          <option value="backslash">{i18n.t("devices.separatorBackslash")}</option>
        </Select>
      </SettingsRow>
    {/if}

    <hr class="border-brand-border/40" />

    <SettingsRow
      label={i18n.t("devices.spaceToKeepFree")}
      for="reserve"
      hint={i18n.t("devices.spaceToKeepFreeHint", { device })}
    >
      <Input
        id="reserve"
        type="number"
        size="sm"
        min="0"
        step="0.5"
        value={reserveGb}
        onchange={(e) =>
          edit(
            (p) =>
              (p.reserveBytes = Math.max(
                0,
                Math.round(Number(e.currentTarget.value) * STORAGE_GB),
              )),
          )}
        class="w-20 tabular-nums"
      />
      <span class="text-sm text-brand-text-secondary">GB</span>
    </SettingsRow>
  </div>
</SettingsDetailModal>
