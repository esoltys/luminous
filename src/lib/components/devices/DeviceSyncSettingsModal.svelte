<!--
  @component
  A device's Sync settings (#2896): its saved profile, the settings that are set once and rarely
  changed. Conversion and album art, the folder layout and playlist files, and the space to keep
  free, laid out as the other settings modals are: a label and hint on the left, a compact control
  on the right. A view of a profile the Sync tab owns: every change goes through `edit`, which
  saves it, so closing the modal straight after an edit never drops it.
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
  // A control that wraps under its label stays at the inline end, as it sits when it fits.
  const ROW = "flex flex-wrap items-center justify-between gap-x-4 gap-y-2 [&>:last-child]:ms-auto";
  const LABEL = "text-sm font-medium text-brand-text-primary";
  const HINT = "text-xs text-brand-text-secondary";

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
    <div class={ROW}>
      <div class="flex flex-col gap-0.5 min-w-0 flex-1 basis-56">
        <label for="convert-mode" class={LABEL}>{i18n.t("devices.convert")}</label>
        <p class="{HINT} flex gap-1.5 {warning ? 'text-brand-text-primary!' : ''}">
          {#if warning}<WarningIcon class="w-3.5 h-3.5 shrink-0 mt-px" />{/if}
          <span>{convertHint}</span>
        </p>
      </div>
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
    </div>

    {#if converting}
      <div class={ROW}>
        <span class={LABEL} id="convert-to-label">{i18n.t("devices.convertTo")}</span>
        <div class="flex items-center gap-2" role="group" aria-labelledby="convert-to-label">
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
      </div>
    {/if}

    <div class={ROW}>
      <label for="art-size" class={LABEL}>{i18n.t("devices.artSize")}</label>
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

    <div class="flex flex-col gap-2 border-t border-brand-border/40 pt-5">
      <div class="flex flex-col gap-0.5 min-w-0">
        <label for="device-folder-template" class={LABEL}>
          {i18n.t("devices.foldersOnDevice")}
        </label>
        {#if examplePath}
          <p class="{HINT} break-all">{examplePath}</p>
        {/if}
      </div>
      <TemplateInput
        id="device-folder-template"
        value={profile.layout.folderTemplate}
        onchange={(v) => edit((p) => (p.layout.folderTemplate = v))}
      />
    </div>

    <div class={ROW}>
      <label for="playlist-files" class={LABEL}>{i18n.t("devices.playlistFiles")}</label>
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

    {#if profile.layout.playlistFormat !== "none"}
      <div class={ROW}>
        <label for="path-separator" class={LABEL}>{i18n.t("devices.pathSeparator")}</label>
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
    {/if}

    <div class="{ROW} border-t border-brand-border/40 pt-5">
      <div class="flex flex-col gap-0.5 min-w-0 flex-1 basis-56">
        <label for="reserve" class={LABEL}>{i18n.t("devices.spaceToKeepFree")}</label>
        <p class={HINT}>{i18n.t("devices.spaceToKeepFreeHint", { device })}</p>
      </div>
      <div class="flex items-center gap-2">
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
      </div>
    </div>
  </div>
</SettingsDetailModal>
