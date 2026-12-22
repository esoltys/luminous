<script lang="ts">
  import { displayPath, storedPath } from "../stores/displayPath.svelte";
  import { untrack } from "svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { onedriveMusicStore } from "../stores/onedriveMusic.svelte";

  function findOnedriveFolder(val: string) {
    return onedriveMusicStore.folders.find(
      (f) => onedriveMusicStore.folderKey(f) === val || String(f.id) === val,
    );
  }
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    SparkleIcon as Sparkles,
    SlidersHorizontalIcon as SlidersHorizontal,
    FolderIcon as Folder,
  } from "phosphor-svelte";
  import X from "./XIcon.svelte";
  import Plus from "./PlusIcon.svelte";
  import { stripEnclosingQuotes, type Rule } from "../utils/filterParser";
  import { extractDecadeNumber } from "../utils/playlist";
  import type { QueuePopulationMode } from "../types";
  import Toggle from "./Toggle.svelte";
  import Select from "./Select.svelte";
  import Button from "./Button.svelte";
  import Input from "./Input.svelte";
  import {
    DATE_FIELDS,
    DATE_OP_CHOICES,
    RELATIVE_UNITS,
    applyDateOpChoice,
    dateOpChoice,
    formatRelative,
    legacyTimestampToDay,
    parseRelative,
    type DateOpChoice,
    type RelativeUnit,
  } from "../utils/dateRule";
  import { TEMPO_BUCKET_OPTIONS, normalizeTempoToken } from "../utils/tempoRule";

  interface Props {
    initialRules?: Rule[];
    editing?: { id: number; name: string; populationMode?: QueuePopulationMode } | null;
    onClose: () => void;
  }

  let { initialRules = [], editing = null, onClose }: Props = $props();

  // "Recently Added", "Not Played Lately", or the field plus its day for a
  // calendar-date rule — the window's size is left to the rule, not the name.
  function dateRulePhrase(r: { field: string; op: string; value: string }): string {
    const choice = dateOpChoice(r.op, r.value);
    const added = r.field === "added";
    if (choice === "within") {
      return added
        ? i18n.t("smartPlaylistBuilder.nameRecentlyAdded", {}, "Recently added")
        : i18n.t("smartPlaylistBuilder.nameRecentlyPlayed", {}, "Recently played");
    }
    if (choice === "outside") {
      return added
        ? i18n.t("smartPlaylistBuilder.nameOlderAdditions", {}, "Older additions")
        : i18n.t("smartPlaylistBuilder.nameNotPlayedLately", {}, "Not played lately");
    }
    const label = added
      ? i18n.t("smartPlaylistBuilder.fieldAdded", {}, "Date added")
      : i18n.t("smartPlaylistBuilder.fieldLastPlayed", {}, "Last played");
    return `${label} ${r.value}`;
  }

  /** Display name of a tempo bucket token, e.g. "down-tempo" → "Down-Tempo BPM". */
  function tempoLabel(token: string): string {
    const option = TEMPO_BUCKET_OPTIONS.find((o) => o.token === token.toLowerCase());
    return option ? i18n.t(option.labelKey) : token;
  }

  function generateSuggestedName(
    ruleList: Array<{ field: string; op: string; value: string }>,
  ): string {
    const activeRules = ruleList.filter((r) => r.value.trim() !== "");
    const fallbackName = i18n.t("smartPlaylistBuilder.fallbackName", {}, "Smart playlist");
    if (activeRules.length === 0) return fallbackName;

    // Detect a decade range: year >= X and year <= Y where Y - X === 9
    const yearGteIdx = activeRules.findIndex(
      (r) => r.field === "year" && (r.op === ">=" || r.op === ">"),
    );
    const yearLteIdx = activeRules.findIndex(
      (r) => r.field === "year" && (r.op === "<=" || r.op === "<"),
    );
    let decadeToken: string | null = null;
    const consumedIndices = new Set<number>();

    if (yearGteIdx !== -1 && yearLteIdx !== -1) {
      const yearGte = activeRules[yearGteIdx];
      const yearLte = activeRules[yearLteIdx];
      const lo = parseInt(yearGte.value.trim(), 10);
      const hi = parseInt(yearLte.value.trim(), 10);
      const loAdj = yearGte.op === ">" ? lo + 1 : lo;
      const hiAdj = yearLte.op === "<" ? hi - 1 : hi;
      if (!isNaN(loAdj) && !isNaN(hiAdj) && hiAdj - loAdj === 9 && loAdj % 10 === 0) {
        decadeToken = extractDecadeNumber(String(loAdj)) ?? `${loAdj}`;
        consumedIndices.add(yearGteIdx);
        consumedIndices.add(yearLteIdx);
      }
    }

    const parts: string[] = [];
    if (decadeToken) parts.push(decadeToken);

    activeRules.forEach((r, idx) => {
      if (consumedIndices.has(idx)) return;
      const val = stripEnclosingQuotes(r.value.trim());
      if (!val) return;

      if (["folder", "subfolder", "directory", "path"].includes(r.field)) {
        const cleanVal = val.replace(/[\\/]+$/, "");
        const baseName = cleanVal.split(/[\\/]/).pop() || cleanVal;
        parts.push(baseName);
      } else if (r.field === "onedrive") {
        const folder = findOnedriveFolder(val);
        parts.push(folder ? onedriveMusicStore.displayName(folder) : val);
      } else if (
        r.field === "genre" ||
        r.field === "artist_tag" ||
        r.field === "artist-tag" ||
        r.field === "language"
      ) {
        parts.push(val.charAt(0).toUpperCase() + val.slice(1));
      } else if (r.field === "artist") {
        parts.push(val);
      } else if (r.field === "album") {
        parts.push(i18n.t("collection.albumPlaylistName", { name: val }));
      } else if (r.field === "year") {
        if (r.op === ">=" || r.op === ">") parts.push(`${val}+`);
        else if (r.op === "<=" || r.op === "<")
          parts.push(i18n.t("smartPlaylistBuilder.yearPrefixPre", { value: val }));
        else parts.push(val);
      } else if (r.field === "tempo") {
        const name = tempoLabel(val);
        parts.push(r.op === "!=" ? i18n.t("smartPlaylistBuilder.nameNotTempo", { name }) : name);
      } else if (r.field === "rating") {
        parts.push(r.op === ">=" || r.op === ">" ? `${val}★+` : `${val}★`);
      } else if (DATE_FIELDS.has(r.field)) {
        parts.push(dateRulePhrase(r));
      } else {
        parts.push(val);
      }
    });

    const mixWord = i18n.t("smartPlaylistBuilder.mixWord", {}, "Mix");
    if (parts.length === 0) return fallbackName;

    if (parts.length === 1) {
      const single = parts[0];
      if (decadeToken && single === decadeToken) {
        return i18n.t(
          "smartPlaylistBuilder.decadeMixSingle",
          { decade: decadeToken, mix: mixWord },
          `${decadeToken}s ${mixWord}`,
        );
      }
      const firstNonYear = activeRules.find((r) => r.field !== "year");
      const firstField = firstNonYear?.field ?? activeRules[0].field;
      if (["folder", "subfolder", "directory", "path", "onedrive"].includes(firstField))
        return single;
      if (
        firstField === "genre" ||
        firstField === "artist_tag" ||
        firstField === "artist-tag" ||
        firstField === "language" ||
        firstField === "tempo"
      )
        return `${single} ${mixWord}`;
      if (firstField === "artist")
        return `${single} ${i18n.t("smartPlaylistBuilder.selectionWord", {}, "Selection")}`;
      if (DATE_FIELDS.has(firstField)) return single;
      if (firstField === "rating")
        return `${single} ${i18n.t("smartPlaylistBuilder.songsWord", {}, "Songs")}`;
      return `${single} ${i18n.t("smartPlaylistBuilder.playlistWord", {}, "Playlist")}`;
    }

    if (decadeToken) {
      const rest = parts.filter((p) => p !== decadeToken);
      return i18n.t(
        "smartPlaylistBuilder.decadeMixCompound",
        { decade: decadeToken, qualifiers: rest.join(" · "), mix: mixWord },
        `${decadeToken}s ${rest.join(" · ")} ${mixWord}`,
      );
    }

    return `${parts.join(" · ")} ${mixWord}`;
  }

  interface RuleItem {
    id: string;
    field: string;
    op: string;
    value: string;
  }

  function createInitialRules(): RuleItem[] {
    if (initialRules && initialRules.length > 0) {
      return initialRules.map((r, i) => ({
        id: `rule_${i}_${Date.now()}`,
        ...r,
        value: DATE_FIELDS.has(r.field) ? legacyTimestampToDay(r.value) : r.value,
      }));
    }
    return [{ id: `rule_0_${Date.now()}`, field: "genre", op: "contains", value: "" }];
  }

  let rules = $state<RuleItem[]>(createInitialRules());
  // When editing an existing playlist, its name was already chosen
  // deliberately (possibly by hand) — don't clobber it with a re-generated
  // suggestion as the user tweaks rules. untrack() signals to Svelte that
  // capturing the initial value only is intentional here.
  let userHasEditedName = $state(untrack(() => editing !== null));
  let playlistName = $state(untrack(() => editing?.name ?? generateSuggestedName(rules)));
  // The mode is picked on the playlist's own page (its tabs), not here: an edit
  // keeps the playlist's current mode, a new playlist starts on "all".
  const populationMode: QueuePopulationMode = untrack(() => editing?.populationMode ?? "all");

  $effect(() => {
    if (!userHasEditedName) {
      playlistName = generateSuggestedName(rules);
    }
  });

  // The OneDrive field is offered once a folder is picked (or a rule already uses it).
  const showOnedriveField = $derived(
    onedriveMusicStore.folders.length > 0 || rules.some((r) => r.field === "onedrive"),
  );

  const availableFields = $derived([
    {
      key: "artist",
      label: i18n.t("smartPlaylistBuilder.fieldArtist", {}, "Artist"),
      type: "text",
    },
    {
      key: "artist_tag",
      label: i18n.t("smartPlaylistBuilder.fieldArtistTag", {}, "Artist tag"),
      type: "text",
    },
    {
      key: "album_artist",
      label: i18n.t("smartPlaylistBuilder.fieldAlbumArtist", {}, "Album artist"),
      type: "text",
    },
    { key: "album", label: i18n.t("smartPlaylistBuilder.fieldAlbum", {}, "Album"), type: "text" },
    { key: "title", label: i18n.t("smartPlaylistBuilder.fieldTitle", {}, "Title"), type: "text" },
    { key: "genre", label: i18n.t("smartPlaylistBuilder.fieldGenre", {}, "Genre"), type: "text" },
    {
      key: "language",
      label: i18n.t("smartPlaylistBuilder.fieldLanguage", {}, "Language"),
      type: "text",
    },
    {
      key: "country",
      label: i18n.t("smartPlaylistBuilder.fieldCountry", {}, "Country (2-letter code)"),
      type: "text",
    },
    {
      key: "folder",
      label: i18n.t("smartPlaylistBuilder.fieldFolder", {}, "Folder / path"),
      type: "text",
    },
    {
      key: "composer",
      label: i18n.t("smartPlaylistBuilder.fieldComposer", {}, "Composer"),
      type: "text",
    },
    { key: "key", label: i18n.t("smartPlaylistBuilder.fieldKey", {}, "Key"), type: "text" },
    { key: "bpm", label: i18n.t("smartPlaylistBuilder.fieldBpm", {}, "BPM"), type: "number" },
    { key: "tempo", label: i18n.t("smartPlaylistBuilder.fieldTempo", {}, "Tempo"), type: "tempo" },
    { key: "year", label: i18n.t("smartPlaylistBuilder.fieldYear", {}, "Year"), type: "number" },
    {
      key: "originalyear",
      label: i18n.t("smartPlaylistBuilder.fieldOriginalYear", {}, "Original year"),
      type: "number",
    },
    {
      key: "rating",
      label: i18n.t("smartPlaylistBuilder.fieldRating", {}, "Rating (stars)"),
      type: "number",
    },
    {
      key: "playcount",
      label: i18n.t("smartPlaylistBuilder.fieldPlayCount", {}, "Play count"),
      type: "number",
    },
    {
      key: "skipcount",
      label: i18n.t("smartPlaylistBuilder.fieldSkipCount", {}, "Skip count"),
      type: "number",
    },
    {
      key: "lastplayed",
      label: i18n.t("smartPlaylistBuilder.fieldLastPlayed", {}, "Last played"),
      type: "date",
    },
    {
      key: "added",
      label: i18n.t("smartPlaylistBuilder.fieldAdded", {}, "Date added"),
      type: "date",
    },
    {
      key: "track",
      label: i18n.t("smartPlaylistBuilder.fieldTrack", {}, "Track #"),
      type: "number",
    },
    { key: "disc", label: i18n.t("smartPlaylistBuilder.fieldDisc", {}, "Disc #"), type: "number" },
    {
      key: "bitrate",
      label: i18n.t("smartPlaylistBuilder.fieldBitrate", {}, "Bitrate"),
      type: "number",
    },
    {
      key: "samplerate",
      label: i18n.t("smartPlaylistBuilder.fieldSampleRate", {}, "Sample rate (Hz)"),
      type: "number",
    },
    {
      key: "bitdepth",
      label: i18n.t("smartPlaylistBuilder.fieldBitDepth", {}, "Bit depth"),
      type: "number",
    },
    {
      key: "format",
      label: i18n.t("smartPlaylistBuilder.fieldFormat", {}, "Format"),
      type: "text",
    },
    {
      key: "lossless",
      label: i18n.t("smartPlaylistBuilder.fieldLossless", {}, "Lossless"),
      type: "boolean",
    },
    {
      key: "channels",
      label: i18n.t("smartPlaylistBuilder.fieldChannels", {}, "Channels"),
      type: "number",
    },
    {
      key: "compilation",
      label: i18n.t("smartPlaylistBuilder.fieldCompilation", {}, "Compilation"),
      type: "boolean",
    },
    {
      key: "duration",
      label: i18n.t("smartPlaylistBuilder.fieldDuration", {}, "Duration (MM:SS or sec)"),
      type: "text",
    },
    ...(showOnedriveField
      ? [
          {
            key: "onedrive",
            label: i18n.t("smartPlaylistBuilder.fieldOnedrive", {}, "OneDrive folder"),
            type: "onedrive",
          },
        ]
      : []),
  ]);

  const dateOpLabels: Record<DateOpChoice, () => string> = {
    "=": () => i18n.t("smartPlaylistBuilder.opDateIs", {}, "is"),
    "!=": () => i18n.t("smartPlaylistBuilder.opDateIsNot", {}, "is not"),
    "<": () => i18n.t("smartPlaylistBuilder.opDateBefore", {}, "before"),
    ">": () => i18n.t("smartPlaylistBuilder.opDateAfter", {}, "after"),
    "<=": () => i18n.t("smartPlaylistBuilder.opDateOnOrBefore", {}, "on or before"),
    ">=": () => i18n.t("smartPlaylistBuilder.opDateOnOrAfter", {}, "on or after"),
    within: () => i18n.t("smartPlaylistBuilder.opDateWithin", {}, "in the last"),
    outside: () => i18n.t("smartPlaylistBuilder.opDateOutside", {}, "not in the last"),
  };

  const relativeUnitLabels: Record<RelativeUnit, () => string> = {
    d: () => i18n.t("smartPlaylistBuilder.unitDays", {}, "days"),
    w: () => i18n.t("smartPlaylistBuilder.unitWeeks", {}, "weeks"),
    m: () => i18n.t("smartPlaylistBuilder.unitMonths", {}, "months"),
    y: () => i18n.t("smartPlaylistBuilder.unitYears", {}, "years"),
  };

  /** Rewrite a date rule's relative window from the count box / unit picker;
   * an empty count leaves the value empty so the rule is dropped. */
  function setRelative(rule: RuleItem, count: string, unit: RelativeUnit) {
    const n = Math.floor(Number(count));
    rule.value = count.trim() !== "" && n >= 0 ? formatRelative(n, unit) : "";
  }

  function getOperatorsForField(fieldKey: string) {
    const fieldObj = availableFields.find((f) => f.key === fieldKey);
    if (fieldObj && fieldObj.type === "boolean") {
      return [{ op: "=", label: i18n.t("smartPlaylistBuilder.opEquals", {}, "=") }];
    }
    if (fieldObj && (fieldObj.type === "tempo" || fieldObj.type === "onedrive")) {
      return [
        { op: "=", label: i18n.t("smartPlaylistBuilder.opIs", {}, "is") },
        { op: "!=", label: i18n.t("smartPlaylistBuilder.opIsNot", {}, "is not") },
      ];
    }
    if (fieldObj && fieldObj.type === "number") {
      return [
        { op: "=", label: i18n.t("smartPlaylistBuilder.opEquals", {}, "=") },
        { op: "!=", label: i18n.t("smartPlaylistBuilder.opNotEquals", {}, "!=") },
        { op: ">=", label: i18n.t("smartPlaylistBuilder.opGte", {}, ">=") },
        { op: "<=", label: i18n.t("smartPlaylistBuilder.opLte", {}, "<=") },
        { op: ">", label: i18n.t("smartPlaylistBuilder.opGt", {}, ">") },
        { op: "<", label: i18n.t("smartPlaylistBuilder.opLt", {}, "<") },
      ];
    }
    return [
      { op: "contains", label: i18n.t("smartPlaylistBuilder.opContains", {}, "contains") },
      { op: "=", label: i18n.t("smartPlaylistBuilder.opTextEquals", {}, "equals") },
      { op: "!=", label: i18n.t("smartPlaylistBuilder.opTextNotEquals", {}, "does not equal") },
    ];
  }

  function addRule() {
    rules = [
      ...rules,
      { id: `rule_${Date.now()}_${Math.random()}`, field: "artist", op: "contains", value: "" },
    ];
  }

  function removeRule(id: string) {
    rules = rules.filter((r) => r.id !== id);
  }

  async function handlePickFolder(rule: RuleItem) {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: i18n.t("smartPlaylistBuilder.selectFolderTitle", {}, "Select folder"),
      });
      if (selected && typeof selected === "string") {
        rule.value = stripEnclosingQuotes(selected);
        rule.op = "=";
        if (!userHasEditedName) {
          playlistName = generateSuggestedName(rules);
        }
      }
    } catch (err) {
      console.error("Failed to open folder picker dialog:", err);
    }
  }

  async function handleSubmit(e: Event) {
    e.preventDefault();
    const name = playlistName.trim();
    if (!name) return;

    const validRules = rules.filter((r) => r.value.trim() !== "");
    // Serialise rules into the filter_parser format:
    //   text contains  → "field:value"      (parser defaults to LIKE for text)
    //   text =         → "field:=value"
    //   text !=        → "field:!=value"
    //   numeric op     → "field:>=value" etc.
    const specString = validRules
      .map((r) => {
        let val = r.value.trim();
        if (["folder", "subfolder", "directory", "path"].includes(r.field)) {
          val = stripEnclosingQuotes(val);
        }
        const opPrefix = r.op === "contains" ? "" : r.op;
        if (/[\s"';]/.test(val) || opPrefix) {
          const escapedVal = val.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
          return `${r.field}:${opPrefix}"${escapedVal}"`;
        }
        return `${r.field}:${opPrefix}${val}`;
      })
      .join("; ");

    try {
      if (editing) {
        if (name !== editing.name) {
          await playlistsStore.renamePlaylist(editing.id, name);
        }
        await playlistsStore.updatePlaylistSpec(editing.id, specString, populationMode);
        collectionStore.closeSmartBuilder();
        navigationStore.viewPlaylist(editing.id);
        return;
      }

      const playlist = await playlistsStore.createPlaylist(name);
      if (playlist && specString) {
        await playlistsStore.updatePlaylistSpec(playlist.id, specString, populationMode);
      }
      collectionStore.closeSmartBuilder();
      if (playlist) {
        navigationStore.viewPlaylist(playlist.id);
      }
    } catch (err) {
      console.error("Failed to save smart playlist:", err);
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      onClose();
    }
  }

  // Reserve room for the floating PlayerBar dock so the modal shrinks and its
  // form scrolls internally instead of sliding underneath it.
  let dockClearance = $derived(playerStore.dockClearancePx);
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  class="fixed inset-0 z-50 flex items-center justify-center modal-scrim p-4"
  style="padding-bottom: {dockClearance + 16}px"
>
  <div
    class="bg-brand-sidebar border border-brand-border rounded-2xl w-full max-w-2xl shadow-2xl overflow-hidden flex flex-col"
    style="max-height: min(90vh, calc(100vh - {dockClearance + 32}px))"
  >
    <div
      class="flex items-center justify-between px-6 py-4 border-b border-brand-border/60 bg-brand-main/50"
    >
      <div class="flex items-center gap-2.5">
        <div class="p-2 rounded-xl bg-brand-accent/20 text-brand-accent-text">
          <Sparkles class="w-5 h-5" />
        </div>
        <div>
          <h2 class="text-base font-bold text-brand-text-primary text-balance">
            {editing
              ? i18n.t("smartPlaylistBuilder.editTitle")
              : i18n.t("smartPlaylistBuilder.createTitle")}
          </h2>
          <p class="text-xs text-brand-text-secondary text-pretty">
            {i18n.t("smartPlaylistBuilder.subtitle")}
          </p>
        </div>
      </div>
      <button
        onclick={onClose}
        class="text-brand-text-secondary hover:text-brand-text-primary p-1.5 rounded-lg hover:bg-brand-main/80 transition-colors"
      >
        <X class="w-4 h-4" />
      </button>
    </div>

    <form onsubmit={handleSubmit} class="p-6 flex-1 overflow-y-auto flex flex-col gap-5">
      <div>
        <label
          for="smart-playlist-name-input"
          class="label-field block text-brand-text-secondary mb-1.5"
        >
          {i18n.t("smartPlaylistBuilder.nameLabel")}
        </label>
        <Input
          id="smart-playlist-name-input"
          type="text"
          bind:value={playlistName}
          oninput={() => {
            userHasEditedName = true;
          }}
          placeholder={i18n.t("smartPlaylistBuilder.namePlaceholder")}
          class="w-full"
          required
        />
      </div>

      <div>
        <div class="flex items-center justify-between mb-2">
          <span class="label-field text-brand-text-secondary flex items-center gap-1.5">
            <SlidersHorizontal class="w-3.5 h-3.5 text-brand-accent-text" />
            {i18n.t("smartPlaylistBuilder.matchingRules")}
          </span>
          <button
            type="button"
            onclick={addRule}
            class="text-xs text-brand-accent-text hover:text-brand-accent-text-hover font-semibold flex items-center gap-1 transition-colors"
          >
            <Plus class="w-3.5 h-3.5" />
            {i18n.t("smartPlaylistBuilder.addRule")}
          </button>
        </div>

        <div class="space-y-2.5">
          {#each rules as rule (rule.id)}
            {const fieldType = $derived(availableFields.find((f) => f.key === rule.field)?.type)}
            <div
              class="flex flex-wrap items-center gap-2 bg-brand-main/60 p-2.5 rounded-xl border border-brand-border/40"
            >
              <Select
                value={rule.field}
                onchange={(e) => {
                  const wasDate = DATE_FIELDS.has(rule.field);
                  const wasTempo = rule.field === "tempo";
                  rule.field = e.currentTarget.value;
                  const ops = getOperatorsForField(rule.field);
                  rule.op = ops[0].op;
                  // A day, window or tempo bucket means nothing to another kind of field.
                  if (wasDate || DATE_FIELDS.has(rule.field) || wasTempo) rule.value = "";
                  // A tempo rule picks from a fixed list, so seed the first
                  // bucket right away rather than leave an empty, dropped rule.
                  if (rule.field === "tempo") rule.value = normalizeTempoToken(rule.value);
                  // Likewise a OneDrive rule picks one of the picked folders.
                  if (rule.field === "onedrive") {
                    const matched = findOnedriveFolder(rule.value);
                    if (matched) {
                      rule.value = onedriveMusicStore.folderKey(matched);
                    } else if (onedriveMusicStore.folders[0]) {
                      rule.value = onedriveMusicStore.folderKey(onedriveMusicStore.folders[0]);
                    } else {
                      rule.value = "";
                    }
                  }
                  // A boolean field has no free-text value to type, so seed
                  // it with a valid "1"/"0" right away — otherwise it'd read
                  // as an empty rule and get dropped from the saved spec.
                  const newFieldType = availableFields.find((f) => f.key === rule.field)?.type;
                  if (newFieldType === "boolean" && rule.value.trim() === "") {
                    rule.value = "1";
                  }
                }}
                class="bg-brand-sidebar border border-brand-border text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent font-medium"
              >
                {#each availableFields as f}
                  <option value={f.key}>{f.label}</option>
                {/each}
              </Select>

              {#if fieldType === "date"}
                <Select
                  value={dateOpChoice(rule.op, rule.value)}
                  onchange={(e) => {
                    Object.assign(
                      rule,
                      applyDateOpChoice(e.currentTarget.value as DateOpChoice, rule),
                    );
                  }}
                  class="bg-brand-sidebar border border-brand-border text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent font-medium"
                >
                  {#each DATE_OP_CHOICES as choice}
                    <option value={choice}>{dateOpLabels[choice]()}</option>
                  {/each}
                </Select>
              {:else if fieldType !== "boolean"}
                <Select
                  value={rule.op}
                  onchange={(e) => {
                    rule.op = e.currentTarget.value;
                  }}
                  class="bg-brand-sidebar border border-brand-border text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent font-medium"
                >
                  {#each getOperatorsForField(rule.field) as opItem}
                    <option value={opItem.op}>{opItem.label}</option>
                  {/each}
                </Select>
              {/if}

              {#if fieldType === "boolean"}
                <div class="flex-1 min-w-0 flex items-center">
                  <Toggle
                    id="rule-toggle-{rule.id}"
                    checked={rule.value.trim() === "1"}
                    onchange={(checked) => {
                      rule.value = checked ? "1" : "0";
                    }}
                    label={availableFields.find((f) => f.key === rule.field)?.label ?? ""}
                  />
                </div>
              {:else if fieldType === "date"}
                {const relative = $derived(parseRelative(rule.value))}
                {#if relative}
                  <div class="flex-1 min-w-48 flex items-center gap-1.5">
                    <Input
                      type="number"
                      value={relative.count}
                      oninput={(e) => setRelative(rule, e.currentTarget.value, relative.unit)}
                      size="sm"
                      surface="sidebar"
                      class="w-20 shrink-0"
                    />
                    <Select
                      value={relative.unit}
                      onchange={(e) =>
                        setRelative(
                          rule,
                          String(relative.count),
                          e.currentTarget.value as RelativeUnit,
                        )}
                      class="bg-brand-sidebar border border-brand-border text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent font-medium"
                    >
                      {#each RELATIVE_UNITS as unit}
                        <option value={unit}>{relativeUnitLabels[unit]()}</option>
                      {/each}
                    </Select>
                  </div>
                {:else}
                  <Input
                    type="date"
                    bind:value={rule.value}
                    size="sm"
                    surface="sidebar"
                    class="flex-1 min-w-44"
                  />
                {/if}
              {:else if fieldType === "tempo"}
                <Select
                  value={normalizeTempoToken(rule.value)}
                  onchange={(e) => {
                    rule.value = e.currentTarget.value;
                    if (!userHasEditedName) playlistName = generateSuggestedName(rules);
                  }}
                  class="flex-1 min-w-44 bg-brand-sidebar border border-brand-border text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent font-medium"
                >
                  {#each TEMPO_BUCKET_OPTIONS as bucket (bucket.token)}
                    <option value={bucket.token}>{i18n.t(bucket.labelKey)}</option>
                  {/each}
                </Select>
              {:else if fieldType === "onedrive"}
                {const selectedFolder = $derived(findOnedriveFolder(rule.value))}
                <Select
                  value={selectedFolder ? onedriveMusicStore.folderKey(selectedFolder) : rule.value}
                  onchange={(e) => {
                    rule.value = e.currentTarget.value;
                    if (!userHasEditedName) playlistName = generateSuggestedName(rules);
                  }}
                  class="flex-1 min-w-44 bg-brand-sidebar border border-brand-border text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent font-medium"
                >
                  {#each onedriveMusicStore.folders as folder (folder.id)}
                    <option value={onedriveMusicStore.folderKey(folder)}>
                      {onedriveMusicStore.displayName(folder)}
                    </option>
                  {/each}
                </Select>
              {:else if rule.field === "folder" || rule.field === "path" || rule.field === "subfolder" || rule.field === "directory"}
                <div class="flex-1 min-w-52 flex items-center gap-1.5">
                  <Input
                    type="text"
                    bind:value={() => displayPath(rule.value), (v) => (rule.value = storedPath(v))}
                    oninput={() => {
                      if (!userHasEditedName) playlistName = generateSuggestedName(rules);
                    }}
                    placeholder={i18n.t(
                      "smartPlaylistBuilder.folderValuePlaceholder",
                      {},
                      "e.g. Radio Downloads or browse...",
                    )}
                    size="sm"
                    surface="sidebar"
                    class="flex-1 min-w-44"
                  />
                  <button
                    type="button"
                    onclick={() => handlePickFolder(rule)}
                    class="p-2 rounded-lg bg-brand-sidebar hover:bg-brand-main text-brand-text-secondary hover:text-brand-text-primary border border-brand-border hover:border-brand-accent/40 transition-colors shrink-0"
                    title={i18n.t("smartPlaylistBuilder.browseFolderTooltip", {}, "Browse folder")}
                  >
                    <Folder class="w-3.5 h-3.5 text-brand-accent-text" />
                  </button>
                </div>
              {:else}
                <Input
                  type="text"
                  bind:value={rule.value}
                  placeholder={i18n.t("smartPlaylistBuilder.valuePlaceholder")}
                  size="sm"
                  surface="sidebar"
                  class="flex-1 min-w-44"
                />
              {/if}

              {#if rules.length > 1}
                <button
                  type="button"
                  onclick={() => removeRule(rule.id)}
                  class="text-brand-text-secondary hover:text-brand-text-primary p-1 rounded-lg transition-colors"
                  title={i18n.t("smartPlaylistBuilder.removeRuleTooltip")}
                >
                  <X class="w-4 h-4" />
                </button>
              {/if}
            </div>
          {/each}
        </div>
      </div>

      <div class="flex items-center justify-end gap-3 pt-4 border-t border-brand-border/60">
        <Button type="button" onclick={onClose} variant="secondary" size="sm">
          {i18n.t("smartPlaylistBuilder.cancel")}
        </Button>
        <Button type="submit" variant="primary" size="sm">
          <Sparkles class="w-3.5 h-3.5" />
          {editing
            ? i18n.t("smartPlaylistBuilder.updateBtn")
            : i18n.t("smartPlaylistBuilder.createBtn")}
        </Button>
      </div>
    </form>
  </div>
</div>
