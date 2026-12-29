<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { updaterStore, MICROSOFT_STORE_APP_URL } from "../stores/updater.svelte";
  import { updateModalStore } from "../stores/updateModal.svelte";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { getVersion } from "@tauri-apps/api/app";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import Button from "./Button.svelte";
  import LinkButton from "./LinkButton.svelte";
  import RadioGroup from "./RadioGroup.svelte";
  import {
    CheckIcon as Check,
    ArrowsClockwiseIcon as RefreshCw,
    ArrowUpIcon as ArrowUp,
    DownloadSimpleIcon as Download,
    WarningIcon as AlertTriangle,
    PackageIcon as Package,
  } from "phosphor-svelte";

  const COPY_FEEDBACK_DURATION_MS = 1500;

  let appVersion = $state("");
  let versionCopied = $state(false);

  // "Import finished"-style success flash for a manual "Check Now" that
  // comes back up-to-date — fired from the click handler only, never for a
  // silent background check.
  let justConfirmedUpToDate = $state(false);
  let downloadPercent = $derived(
    updaterStore.downloadProgress?.total
      ? Math.min(
          100,
          Math.round(
            (updaterStore.downloadProgress.downloaded / updaterStore.downloadProgress.total) * 100,
          ),
        )
      : null,
  );

  // Ticks every 30s so the "checked N minutes ago" text stays current without a manual refresh.
  const CHECKED_AGO_TICK_MS = 30_000;
  let checkedAgoTick = $state(0);
  $effect(() => {
    const interval = setInterval(() => {
      checkedAgoTick++;
    }, CHECKED_AGO_TICK_MS);
    return () => clearInterval(interval);
  });

  let checkedAgoText = $derived.by(() => {
    checkedAgoTick;
    if (!updaterStore.lastCheckedAt) return "";
    const diffMinutes = Math.floor((Date.now() - updaterStore.lastCheckedAt) / 60_000);
    let relative: string;
    if (diffMinutes < 1) {
      relative = i18n.t("playlists.relativeJustNow");
    } else if (diffMinutes < 60) {
      relative = i18n.plural("playlists.relativeMinutesAgo", diffMinutes);
    } else {
      const diffHours = Math.floor(diffMinutes / 60);
      relative = i18n.plural("playlists.relativeHoursAgo", diffHours);
    }
    // The playlists.* relative-time strings are capitalized for standalone use (e.g. a
    // Date Added column); lowercase the leading letter here since we're splicing it mid-sentence.
    const midSentence = relative.charAt(0).toLocaleLowerCase() + relative.slice(1);
    return i18n.t("settings.updateLastChecked", { time: midSentence });
  });

  let versionOnly = $derived(appVersion.split("#")[0] ?? "");
  let buildHash = $derived(appVersion.includes("#") ? appVersion.split("#")[1] : "");

  let updateHeaderSubtitle = $derived.by(() => {
    const parts: string[] = [];
    if (versionOnly) parts.push(`v${versionOnly}`);
    if (buildHash) parts.push(i18n.t("settings.updateBuildLabel", { hash: buildHash }));
    if (checkedAgoText) parts.push(checkedAgoText);
    return parts.join(" · ");
  });

  let updateHeaderTitle = $derived.by(() => {
    if (!prefs.onlineEnabled) return i18n.t("settings.updateChecksOfflineTitle");
    if (!updaterStore.updateCheckEnabled) return i18n.t("settings.updateChecksDisabledTitle");
    switch (updaterStore.checkStatus) {
      case "checking":
        return i18n.t("settings.updateCheckingTitle");
      case "error":
        return i18n.t("settings.updateError");
      case "available":
        return i18n.t("settings.updateAvailableTitle", { version: updaterStore.latestVersion });
      case "up-to-date":
        return i18n.t("settings.updateUpToDate");
      default:
        return i18n.t("settings.appAndUpdatesTitle");
    }
  });

  const UPDATE_POLICIES: Array<{
    id: "never" | "notify" | "auto";
    labelKey: string;
    hintKey: string;
  }> = [
    {
      id: "never",
      labelKey: "settings.updatePolicyNever",
      hintKey: "settings.updatePolicyNeverHint",
    },
    {
      id: "notify",
      labelKey: "settings.updatePolicyNotify",
      hintKey: "settings.updatePolicyNotifyHint",
    },
    { id: "auto", labelKey: "settings.updatePolicyAuto", hintKey: "settings.updatePolicyAutoHint" },
  ];

  let confirmedTimer: ReturnType<typeof setTimeout> | undefined;

  async function checkNow() {
    await updaterStore.checkForUpdates();
    if (updaterStore.checkStatus !== "up-to-date") return;
    clearTimeout(confirmedTimer);
    justConfirmedUpToDate = true;
    confirmedTimer = setTimeout(() => {
      justConfirmedUpToDate = false;
    }, 320);
  }

  async function copyVersion() {
    try {
      await navigator.clipboard.writeText(appVersion);
      versionCopied = true;
      setTimeout(() => {
        versionCopied = false;
      }, COPY_FEEDBACK_DURATION_MS);
    } catch (e) {
      console.error("Failed to copy version to clipboard:", e);
    }
  }

  function getFormatName(fmt: string, fallback: string): string {
    switch (fmt) {
      case "windows_setup":
        return i18n.t("settings.formatWindowsSetup", {}, fallback);
      case "windows_portable":
        return i18n.t("settings.formatWindowsPortable", {}, fallback);
      case "msix":
        return i18n.t("settings.formatMsix", {}, fallback);
      case "appimage":
        return i18n.t("settings.formatAppImage", {}, fallback);
      case "deb":
        return i18n.t("settings.formatDeb", {}, fallback);
      case "rpm":
        return i18n.t("settings.formatRpm", {}, fallback);
      case "snap":
        return i18n.t("settings.formatSnap", {}, fallback);
      case "system_pkg":
        return i18n.t("settings.formatSystemPkg", {}, fallback);
      default:
        return fallback;
    }
  }

  let formatName = $derived(
    getFormatName(updaterStore.installFormat.format, updaterStore.installFormat.human_name),
  );

  let installedAsText = $derived(
    updaterStore.installFormat.source
      ? i18n.t("settings.updateInstalledAsFromFooter", {
          format: formatName,
          source: updaterStore.installFormat.source,
        })
      : i18n.t("settings.updateInstalledAsFooter", { format: formatName }),
  );

  onMount(async () => {
    let ver = "";
    try {
      ver = await getVersion();
    } catch {
      // Not in Tauri context
    }

    let hash = "";
    try {
      hash = await invoke<string>("get_commit_hash");
    } catch {
      hash = (import.meta as any).env?.VITE_COMMIT_HASH || "";
    }

    if (ver && hash) {
      appVersion = `${ver}#${hash}`;
    } else if (ver) {
      appVersion = ver;
    } else if (hash) {
      appVersion = `#${hash}`;
    }

    updaterStore.init();
  });
</script>

{#snippet whatsNewLink()}
  {#if versionOnly}
    <LinkButton
      tone="accent"
      onclick={() => updateModalStore.showForVersion(versionOnly, i18n.currentLocale)}
      class="font-medium shrink-0"
    >
      {i18n.t("settings.whatsNewLink", {}, "What's new…")}
    </LinkButton>
  {/if}
{/snippet}

{#if updaterStore.isExternallyManaged}
  <div class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 space-y-5">
    <div class="pb-4 border-b border-brand-border/50 flex items-center gap-3 min-w-0">
      <div
        class="w-9 h-9 rounded-full shrink-0 flex items-center justify-center bg-brand-accent/15 text-brand-accent-text"
      >
        <Package class="w-4.5 h-4.5" />
      </div>
      <button
        onclick={copyVersion}
        class="min-w-0 text-start group"
        title={i18n.t("settings.copyVersionHint")}
      >
        <h3 class="font-bold text-sm text-brand-text-primary truncate">
          {i18n.t("settings.appAndUpdatesTitle")}
        </h3>
        <p
          class="text-xs text-brand-text-secondary leading-relaxed truncate group-hover:text-brand-text-primary transition-colors"
        >
          {versionCopied
            ? i18n.t("settings.copiedLabel")
            : updateHeaderSubtitle || `v${versionOnly}`}
        </p>
      </button>
    </div>

    {#if updaterStore.externallyManagedFormat === "msix"}
      <div class="flex flex-wrap items-center justify-between gap-4">
        <p class="text-sm text-brand-text-secondary leading-relaxed">
          {i18n.t(
            "settings.updateReviewStorePrompt",
            {},
            "Enjoying Luminous? Leaving a review helps others find it.",
          )}
        </p>
        <button
          type="button"
          onclick={() => openExternalUrl(MICROSOFT_STORE_APP_URL)}
          class="inline-flex items-center gap-2.5 px-4 py-2 rounded-lg bg-[#2f2b33] hover:bg-[#3a353f] active:scale-[0.98] border border-white/15 text-white text-sm font-semibold transition-[background-color,border-color,transform] duration-100 shrink-0 focus:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent"
        >
          <svg
            aria-hidden="true"
            width="20"
            height="20"
            viewBox="10 11 22 22"
            fill="none"
            class="shrink-0"
          >
            <g clip-path="url(#ms-store-clip)">
              <path
                d="M10.3438 14.6667C10.3438 14.1604 10.7542 13.75 11.2604 13.75H30.7396C31.2458 13.75 31.6562 14.1604 31.6562 14.6667V28.5313C31.6562 30.6196 29.9633 32.3125 27.875 32.3125H14.125C12.0367 32.3125 10.3438 30.6196 10.3438 28.5313V14.6667Z"
                fill="url(#ms-store-paint0)"
              />
              <path
                d="M15.8438 14.4375V12.375C15.8438 11.9953 16.1516 11.6875 16.5313 11.6875H25.4688C25.8484 11.6875 26.1562 11.9953 26.1562 12.375V14.4375"
                stroke="url(#ms-store-paint1)"
                stroke-width="1.375"
                stroke-linecap="round"
              />
              <rect x="16.5312" y="11" width="8.9375" height="1.375" fill="url(#ms-store-paint2)" />
              <path d="M20.6565 18.5625H16.5315V22.6875H20.6565V18.5625Z" fill="#F25022" />
              <path d="M25.4688 18.5625H21.3438V22.6875H25.4688V18.5625Z" fill="#7FBA00" />
              <path d="M25.4688 23.375H21.3438V27.5H25.4688V23.375Z" fill="#FFB900" />
              <path d="M20.6562 23.375H16.5312V27.5H20.6562V23.375Z" fill="#00A4EF" />
            </g>
            <defs>
              <linearGradient
                id="ms-store-paint0"
                x1="15.1875"
                y1="11.0078"
                x2="19.6603"
                y2="31.5495"
                gradientUnits="userSpaceOnUse"
              >
                <stop offset="0.270833" stop-color="white" />
                <stop offset="1" stop-color="#DFDFDF" />
              </linearGradient>
              <linearGradient
                id="ms-store-paint1"
                x1="21"
                y1="11.6875"
                x2="21.1934"
                y2="14.6494"
                gradientUnits="userSpaceOnUse"
              >
                <stop stop-color="#30DAFF" />
                <stop offset="1" stop-color="#0094D4" />
              </linearGradient>
              <linearGradient
                id="ms-store-paint2"
                x1="20.5035"
                y1="11"
                x2="20.5035"
                y2="12.375"
                gradientUnits="userSpaceOnUse"
              >
                <stop stop-color="#22BCFF" />
                <stop offset="1" stop-color="#0088F0" />
              </linearGradient>
              <clipPath id="ms-store-clip">
                <rect width="22" height="22" fill="white" transform="translate(10 11)" />
              </clipPath>
            </defs>
          </svg>
          <span>{i18n.t("settings.updateViewInStore", {}, "View in Store")}</span>
        </button>
      </div>
    {:else}
      <div class="flex items-center gap-3">
        <div class="min-w-0 space-y-1">
          <h4 class="font-bold text-sm text-brand-text-primary">
            {i18n.t(
              "settings.updateManagedByPackageManagerTitle",
              {},
              "Managed by your package manager",
            )}
          </h4>
          <p class="text-xs text-brand-text-secondary leading-relaxed">
            {i18n.t(
              "settings.updateManagedByPackageManagerDesc",
              { format: formatName },
              "Updates for your {format} install are handled by your system package manager.",
            )}
          </p>
        </div>
      </div>
    {/if}

    <div
      class="flex items-center justify-between gap-4 pt-3 border-t border-brand-border/50 text-xs text-brand-text-secondary"
    >
      <span>
        {#if updaterStore.externallyManagedFormat === "msix"}
          {i18n.t("settings.updateManagedByStoreDesc", {}, "Updates are installed automatically.")}
        {:else}
          {installedAsText}
        {/if}
      </span>
      {@render whatsNewLink()}
    </div>
  </div>
{:else}
  <div class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 space-y-5">
    <div class="pb-4 border-b border-brand-border/50 flex items-center justify-between gap-4">
      <div class="flex items-center gap-3 min-w-0">
        <div
          class="relative w-9 h-9 rounded-full shrink-0 flex items-center justify-center {updaterStore.checkStatus ===
          'error'
            ? 'bg-brand-text-primary/10 text-brand-text-primary border border-brand-border'
            : updaterStore.checkStatus === 'available'
              ? 'bg-brand-accent/20 text-brand-accent-text border border-brand-accent/30'
              : 'bg-brand-accent/15 text-brand-accent-text'}"
        >
          {#if !updaterStore.updateCheckEnabled}
            <Download class="w-4.5 h-4.5" />
          {:else if updaterStore.checkStatus === "checking"}
            <RefreshCw class="w-4.5 h-4.5 animate-spin" />
          {:else if updaterStore.checkStatus === "error"}
            <AlertTriangle class="w-4.5 h-4.5" />
          {:else if updaterStore.checkStatus === "available"}
            <ArrowUp class="w-4.5 h-4.5 stroke-[2.5]" />
          {:else}
            <span class="relative inline-flex items-center justify-center">
              {#if justConfirmedUpToDate}
                <span class="absolute inset-0 rounded-full anim-glow-ring"></span>
              {/if}
              <Check class="w-4.5 h-4.5 {justConfirmedUpToDate ? 'anim-check-pop' : ''}" />
            </span>
          {/if}
        </div>
        <button
          onclick={copyVersion}
          class="min-w-0 text-start group"
          title={i18n.t("settings.copyVersionHint")}
        >
          <h3 class="font-bold text-sm text-brand-text-primary truncate">{updateHeaderTitle}</h3>
          <p
            class="text-xs text-brand-text-secondary leading-relaxed truncate group-hover:text-brand-text-primary transition-colors"
          >
            {#if versionCopied}
              {i18n.t("settings.copiedLabel")}
            {:else if updaterStore.checkStatus === "error" && updaterStore.errorMessage}
              {updaterStore.errorMessage}
            {:else}
              {updateHeaderSubtitle}
            {/if}
          </p>
        </button>
      </div>
      <Button
        onclick={checkNow}
        disabled={updaterStore.checkStatus === "checking" || !prefs.onlineEnabled}
        variant="secondary"
        size="sm"
        class="shrink-0"
      >
        <RefreshCw
          class="w-3.5 h-3.5 {updaterStore.checkStatus === 'checking'
            ? 'animate-spin text-brand-accent-text'
            : ''}"
        />
        {updaterStore.checkStatus === "checking"
          ? i18n.t("settings.updateChecking")
          : i18n.t("settings.updateCheckNowBtn")}
      </Button>
    </div>

    {#if updaterStore.updateAvailable || updaterStore.installStatus !== "idle"}
      <div
        class="bg-brand-accent/10 border border-brand-accent/30 rounded-xl p-4 flex items-center justify-between gap-4 anim-card-materialize"
      >
        <div class="flex items-center gap-3 min-w-0">
          <div
            class="relative w-9 h-9 rounded-lg bg-brand-accent/20 text-brand-accent-text border border-brand-accent/30 flex items-center justify-center shrink-0"
          >
            {#if updaterStore.installStatus === "ready-to-restart"}
              <Check class="w-5 h-5 stroke-[2.5]" />
            {:else}
              <span
                class="absolute -top-1 -end-1 w-2.5 h-2.5 rounded-full bg-brand-accent anim-badge-glow"
              ></span>
              <ArrowUp class="w-5 h-5 stroke-[2.5]" />
            {/if}
          </div>
          <div class="min-w-0 space-y-1">
            <p class="text-sm font-bold text-brand-text-primary">
              {i18n.t("settings.updateAvailableTitle", { version: updaterStore.latestVersion })}
            </p>
            {#if updaterStore.installStatus === "downloading"}
              <p class="text-xs text-brand-text-secondary">
                {downloadPercent !== null
                  ? i18n.t(
                      "settings.updateDownloadingProgress",
                      { percent: downloadPercent },
                      "Downloading update... {percent}%",
                    )
                  : i18n.t("settings.updateDownloading", {}, "Downloading update...")}
              </p>
              {#if downloadPercent !== null}
                <div class="w-40 h-1.5 rounded-full bg-brand-border/60 overflow-hidden">
                  <div
                    class="h-full bg-brand-accent transition-all duration-200"
                    style="width: {downloadPercent}%"
                  ></div>
                </div>
              {/if}
            {:else if updaterStore.installStatus === "ready-to-restart"}
              <p class="text-xs text-brand-text-secondary">
                {i18n.t(
                  "settings.updateReadyToRestart",
                  {},
                  "Update downloaded — restart to finish installing.",
                )}
              </p>
            {:else if updaterStore.installStatus === "error"}
              <p class="text-xs text-brand-text-secondary">
                {updaterStore.errorMessage || i18n.t("settings.updateInstallError")}
              </p>
            {:else}
              <p class="text-xs text-brand-text-secondary">
                {updaterStore.installFormat.supports_self_update
                  ? i18n.t(
                      "settings.updateDirectReady",
                      {},
                      "In-app update ready for direct installation.",
                    )
                  : i18n.t(
                      "settings.updateGithubLink",
                      {},
                      "Download update payload directly from GitHub Releases.",
                    )}
              </p>
            {/if}
          </div>
        </div>

        {#if updaterStore.installFormat.supports_self_update}
          {#if updaterStore.installStatus === "ready-to-restart"}
            <Button
              onclick={() => updaterStore.restartNow()}
              variant="primary"
              size="sm"
              class="shrink-0"
            >
              <RefreshCw class="w-4 h-4" />
              {i18n.t("settings.updateRestartBtn", {}, "Restart to update")}
            </Button>
          {:else if updaterStore.installStatus === "downloading"}
            <Button disabled variant="primary" size="sm" class="shrink-0">
              <RefreshCw class="w-4 h-4 animate-spin" />
              {i18n.t("settings.updateDownloadingBtn", {}, "Downloading...")}
            </Button>
          {:else}
            <Button
              onclick={() => updaterStore.downloadAndInstall()}
              variant="primary"
              size="sm"
              class="shrink-0"
            >
              <Download class="w-4 h-4" />
              {updaterStore.installStatus === "error"
                ? i18n.t("settings.updateRetryBtn", {}, "Retry")
                : i18n.t("settings.updateDownloadBtn")}
            </Button>
          {/if}
        {:else}
          <Button
            onclick={() => openExternalUrl(updaterStore.releaseUrl)}
            variant="primary"
            size="sm"
            class="shrink-0"
          >
            <Download class="w-4 h-4" />
            {i18n.t("settings.updateDownloadGithubBtn")}
          </Button>
        {/if}
      </div>
    {/if}

    <div>
      <h4 class="label-heading text-brand-text-secondary mb-3" id="update-policy-heading">
        {i18n.t("settings.updatePolicyTitle")}
      </h4>
      <RadioGroup
        ariaLabelledby="update-policy-heading"
        class="grid grid-cols-1 @xl:grid-cols-3 gap-3"
        value={updaterStore.updatePolicy}
        onchange={(id) => updaterStore.setUpdatePolicy(id)}
        options={UPDATE_POLICIES.map((policy) => ({
          value: policy.id,
          label: i18n.t(policy.labelKey),
          description:
            policy.id === "auto" && !updaterStore.installFormat.supports_self_update
              ? i18n.t(
                  "settings.updateGithubLink",
                  {},
                  "Download update payload directly from GitHub Releases.",
                )
              : i18n.t(policy.hintKey),
          disabled: policy.id === "auto" && !updaterStore.installFormat.supports_self_update,
        }))}
        optionClass={(_opt, { selected }) =>
          `bg-brand-main/50 border-2 rounded-xl p-4 flex flex-col items-start gap-1 text-start transition-colors duration-200 w-full disabled:opacity-40 disabled:cursor-not-allowed ${
            selected
              ? "border-brand-accent shadow-md shadow-brand-accent/5"
              : "border-brand-border/60 hover:border-brand-accent/40"
          }`}
      >
        {#snippet option(policy)}
          <span class="font-semibold text-sm text-brand-text-primary">
            {policy.label}
          </span>
          <span class="text-xs text-brand-text-secondary leading-relaxed">
            {policy.description}
          </span>
        {/snippet}
      </RadioGroup>
    </div>

    <div
      class="flex items-center justify-between gap-4 pt-3 border-t border-brand-border/50 text-xs text-brand-text-secondary"
    >
      <span>
        {installedAsText}
        — {updaterStore.installFormat.supports_self_update
          ? i18n.t("settings.updateAutoSupportedFooter")
          : updaterStore.installFormat.format === "appimage"
            ? i18n.t(
                "settings.updateNotifyOnlyAppImageFooter",
                {},
                "notify only, download the new AppImage",
              )
            : updaterStore.installFormat.is_portable
              ? i18n.t(
                  "settings.updateNotifyOnlyPortableFooter",
                  {},
                  "notify only, download the new portable release ZIP",
                )
              : i18n.t("settings.updateNotifyOnlyFooter")}
      </span>
      {@render whatsNewLink()}
    </div>
  </div>
{/if}
