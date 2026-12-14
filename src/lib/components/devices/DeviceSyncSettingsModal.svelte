<!--
  @component
  A device's Sync settings (#2896): its saved profile, the settings that are set once and rarely
  changed. Conversion, the folder layout and playlist files, album art size and the space to keep
  free. A view of a profile the Sync tab owns: every change goes through `edit`, which saves it,
  so closing the modal straight after an edit never drops it.
-->
<script lang="ts">
  import { SlidersHorizontalIcon, WarningIcon } from "phosphor-svelte";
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
  import SettingsDetailSection from "../SettingsDetailSection.svelte";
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
  const SELECT_CLASS =
    "w-full ps-3 pe-8 py-2 rounded-lg bg-brand-main/60 border border-brand-border/60 text-sm";

  const bitrates = $derived(
    formats.find((f) => f.format === profile.convert.format)?.bitratesKbps ?? [],
  );
  const convertHint = $derived(
    warning ??
      i18n.t(
        profile.convert.mode === "never" ? "devices.convertNeverHint" : "devices.convertCacheHint",
        { device },
      ),
  );
  const playlistFolder = $derived(`/${profile.playlistsPath.replace(/^[/\\]+/, "")}`);
  const reserveGb = $derived(Math.round((profile.reserveBytes / STORAGE_GB) * 10) / 10);
</script>

<SettingsDetailModal title={i18n.t("devices.syncSettings")} {status} {onClose}>
  {#snippet icon()}<SlidersHorizontalIcon
      class="w-5 h-5 text-brand-accent-text"
      aria-hidden="true"
    />{/snippet}

  <SettingsDetailSection title={i18n.t("devices.sectionConversion")}>
    <div class="flex flex-col gap-1.5">
      <label for="convert-mode" class="text-sm font-semibold text-brand-text-primary">
        {i18n.t("devices.convert")}
      </label>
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
      {#if profile.convert.mode !== "never"}
        <div class="grid grid-cols-2 gap-2">
          <Select
            value={profile.convert.format}
            ariaLabel={i18n.t("devices.convertFormat")}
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
        </div>
      {/if}
      <p
        class="text-xs flex gap-1.5 {warning
          ? 'text-brand-text-primary'
          : 'text-brand-text-secondary'}"
      >
        {#if warning}<WarningIcon class="w-3.5 h-3.5 shrink-0 mt-px" />{/if}
        <span>{convertHint}</span>
      </p>
    </div>
  </SettingsDetailSection>

  <SettingsDetailSection title={i18n.t("devices.sectionFolders")}>
    <div class="flex flex-col gap-1.5">
      <label for="device-folder-template" class="text-sm font-semibold text-brand-text-primary">
        {i18n.t("devices.foldersOnDevice")}
      </label>
      <TemplateInput
        id="device-folder-template"
        value={profile.layout.folderTemplate}
        onchange={(v) => edit((p) => (p.layout.folderTemplate = v))}
      />
      {#if examplePath}
        <p class="text-xs text-brand-text-secondary break-all">{examplePath}</p>
      {/if}
    </div>
    <div class="flex flex-col gap-1.5">
      <label for="playlist-files" class="text-sm font-semibold text-brand-text-primary">
        {i18n.t("devices.playlistFiles")}
      </label>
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
    </div>
    <div class="flex flex-col gap-1.5">
      <label for="path-separator" class="text-sm font-semibold text-brand-text-primary">
        {i18n.t("devices.pathSeparator")}
      </label>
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
    </div>
  </SettingsDetailSection>

  <SettingsDetailSection title={i18n.t("devices.sectionSpace")}>
    <div class="flex flex-col gap-1.5">
      <label for="reserve" class="text-sm font-semibold text-brand-text-primary">
        {i18n.t("devices.spaceToKeepFree")}
      </label>
      <div class="flex items-center gap-2">
        <Input
          id="reserve"
          type="number"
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
          class="w-24 tabular-nums"
        />
        <span class="text-sm text-brand-text-secondary">GB</span>
      </div>
    </div>
    <div class="flex flex-col gap-1.5">
      <label for="art-size" class="text-sm font-semibold text-brand-text-primary">
        {i18n.t("devices.artSize")}
      </label>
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
    </div>
  </SettingsDetailSection>
</SettingsDetailModal>
