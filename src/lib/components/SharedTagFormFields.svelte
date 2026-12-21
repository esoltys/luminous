<script lang="ts">
  import { onMount } from "svelte";
  import { LockIcon as Lock } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { tagsStore } from "../stores/tags.svelte";
  import { collectUniqueValues } from "../utils/multiValue";
  import FormField from "./FormField.svelte";
  import Input from "./Input.svelte";
  import ChipInput from "./ChipInput.svelte";
  import Checkbox from "./Checkbox.svelte";
  import type { MixedField } from "../utils/mixedField.svelte";
  import type { SharedTagFields } from "../utils/sharedTagFields.svelte";

  /** Shared embedded-tag form grid used by both AlbumTagEditor and
      AlbumProfileEditor, including compilation lock-to-Various-Artists
      behavior and Sort Overrides. */
  let {
    fields,
    disabled = false,
  }: {
    fields: SharedTagFields;
    disabled?: boolean;
  } = $props();

  onMount(() => {
    if (!tagsStore.loaded) tagsStore.load().catch(() => {});
  });

  const VARIOUS_ARTISTS = "Various Artists";

  let albumArtistSuggestions = $derived(
    collectUniqueValues(collectionStore.songs.flatMap((s) => [s.album_artist, s.artist])),
  );
  let composerSuggestions = $derived(
    collectUniqueValues(collectionStore.songs.map((s) => s.composer)),
  );
  // Puts back whatever was in Album Artist before the Compilation toggle
  // overwrote it, so unchecking restores it instead of leaving "Various
  // Artists" behind.
  let restoreAlbumArtist: (() => void) | null = null;

  function handleCompilationToggle(next: boolean) {
    if (next) {
      restoreAlbumArtist = fields.albumArtist.snapshot();
      fields.albumArtist.set(VARIOUS_ARTISTS);
    } else if (restoreAlbumArtist) {
      restoreAlbumArtist();
      restoreAlbumArtist = null;
    }
    fields.compilation.set(next);
  }

  /** A field's placeholder: "Mixed" while the tracks disagree. */
  function mixedOr(showsMixed: boolean, fallback?: string): string | undefined {
    return showsMixed ? i18n.t("albumTagEditor.mixedValues") : fallback;
  }

  function setIntField(field: MixedField<number>, raw: string) {
    const val = parseInt(raw, 10);
    field.set(isNaN(val) ? null : val);
  }
</script>

<div class="grid grid-cols-2 gap-4">
  <FormField label={i18n.t("albumTagEditor.albumField")} for="album-tag-album" span2>
    <Input
      id="album-tag-album"
      bind:value={() => fields.album.value ?? "", (v) => fields.album.set(v)}
      placeholder={mixedOr(fields.album.showsMixed)}
      {disabled}
      size="sm"
      class="w-full"
    />
  </FormField>

  <FormField label={i18n.t("albumTagEditor.albumArtistField")} for="album-tag-albumartist" span2>
    {#if fields.compilation.value === true && fields.albumArtist.value === VARIOUS_ARTISTS}
      <div class="flex items-center h-9">
        <span
          class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full border border-brand-border bg-brand-main text-xs font-semibold text-brand-text-primary"
        >
          {VARIOUS_ARTISTS}
          <Lock class="w-3 h-3 text-brand-text-secondary shrink-0" />
        </span>
      </div>
    {:else}
      <ChipInput
        id="album-tag-albumartist"
        bind:value={() => fields.albumArtist.value ?? "", (v) => fields.albumArtist.set(v)}
        {disabled}
        placeholder={mixedOr(
          fields.albumArtist.showsMixed,
          i18n.t("albumTagEditor.albumArtistPlaceholder"),
        )}
        suggestions={albumArtistSuggestions}
        class="w-full"
      />
    {/if}
  </FormField>

  <Checkbox
    id="album-tag-compilation"
    checked={fields.compilation.value === true}
    indeterminate={fields.compilation.showsMixed}
    onchange={handleCompilationToggle}
    {disabled}
    label={i18n.t("albumTagEditor.compilationField")}
    class="col-span-2"
  />

  <FormField label={i18n.t("tagEditor.composerField")} for="album-tag-composer" span2>
    <ChipInput
      id="album-tag-composer"
      bind:value={() => fields.composer.value ?? "", (v) => fields.composer.set(v)}
      {disabled}
      placeholder={mixedOr(fields.composer.showsMixed, i18n.t("tagEditor.composerPlaceholder"))}
      suggestions={composerSuggestions}
      class="w-full"
    />
  </FormField>

  <FormField
    label={i18n.t("albumTagEditor.genreField")}
    for="album-tag-genre"
    span2
    tooltip={i18n.t(
      "albumTagEditor.genreTooltip",
      {},
      "Drag chips to reorder — the first value is treated as the main genre in the Genres tab, the rest as subgenres of it.",
    )}
  >
    <ChipInput
      id="album-tag-genre"
      bind:value={() => fields.genre.value ?? "", (v) => fields.genre.set(v)}
      {disabled}
      placeholder={mixedOr(fields.genre.showsMixed, i18n.t("albumTagEditor.genrePlaceholder"))}
      suggestions={tagsStore.allTags.map((t) => t.name)}
      class="w-full"
    />
  </FormField>

  <FormField label={i18n.t("albumTagEditor.yearField")} for="album-tag-year">
    <Input
      id="album-tag-year"
      type="number"
      value={fields.year.value ?? ""}
      {disabled}
      placeholder={mixedOr(fields.year.showsMixed)}
      oninput={(e) => setIntField(fields.year, e.currentTarget.value)}
      size="sm"
      class="w-full"
    />
  </FormField>

  <FormField
    label={i18n.t("tagEditor.originalYearField")}
    for="album-tag-originalyear"
    tooltip={i18n.t("tagEditor.originalYearTooltip")}
  >
    <Input
      id="album-tag-originalyear"
      type="number"
      value={fields.originalyear.value ?? ""}
      {disabled}
      placeholder={mixedOr(fields.originalyear.showsMixed)}
      oninput={(e) => setIntField(fields.originalyear, e.currentTarget.value)}
      size="sm"
      class="w-full"
    />
  </FormField>

  <FormField
    label={i18n.t("albumTagEditor.languageField")}
    for="album-tag-language"
    tooltip={i18n.t("albumTagEditor.languageTooltip")}
  >
    <Input
      id="album-tag-language"
      value={fields.language.value ?? ""}
      {disabled}
      placeholder={mixedOr(
        fields.language.showsMixed,
        i18n.t("albumTagEditor.languagePlaceholder"),
      )}
      oninput={(e) => fields.language.set(e.currentTarget.value)}
      size="sm"
      class="w-full"
    />
  </FormField>

  <FormField
    label={i18n.t("tagEditor.groupingField")}
    for="album-tag-grouping"
    tooltip={i18n.t("tagEditor.groupingTooltip")}
  >
    <Input
      id="album-tag-grouping"
      value={fields.grouping.value ?? ""}
      {disabled}
      placeholder={mixedOr(fields.grouping.showsMixed)}
      oninput={(e) => fields.grouping.set(e.currentTarget.value)}
      size="sm"
      class="w-full"
    />
  </FormField>

  <FormField label={i18n.t("albumTagEditor.discField")} for="album-tag-disc">
    <Input
      id="album-tag-disc"
      type="number"
      value={fields.disc.value ?? ""}
      {disabled}
      placeholder={mixedOr(fields.disc.showsMixed)}
      oninput={(e) => setIntField(fields.disc, e.currentTarget.value)}
      size="sm"
      class="w-full"
    />
  </FormField>

  <FormField label={i18n.t("tagEditor.discSubtitleField")} for="album-tag-disc-subtitle" span2>
    <Input
      id="album-tag-disc-subtitle"
      value={fields.discSubtitle.value ?? ""}
      {disabled}
      placeholder={mixedOr(
        fields.discSubtitle.showsMixed,
        i18n.t("tagEditor.discSubtitlePlaceholder"),
      )}
      oninput={(e) => fields.discSubtitle.set(e.currentTarget.value)}
      size="sm"
      class="w-full"
    />
  </FormField>

  <!-- Sort Overrides ("Sort As") -->
  <details
    class="col-span-2 group border border-brand-border rounded-lg bg-brand-sidebar/40 overflow-hidden"
  >
    <summary
      class="flex items-center justify-between px-3 py-2 text-xs font-semibold text-brand-text-secondary cursor-pointer select-none hover:text-brand-text-primary transition-colors"
    >
      <span>{i18n.t("sortOverrides.heading")}</span>
      <span
        class="text-[10px] text-brand-text-secondary group-open:rotate-180 transition-transform"
      >
        ▼
      </span>
    </summary>
    <div class="p-3 pt-2 grid grid-cols-2 gap-3 border-t border-brand-border/60">
      <FormField label={i18n.t("sortOverrides.album")} for="album-tag-albumsort">
        <Input
          id="album-tag-albumsort"
          bind:value={() => fields.albumsort.value ?? "", (v) => fields.albumsort.set(v)}
          placeholder={mixedOr(fields.albumsort.showsMixed)}
          {disabled}
          size="sm"
          class="w-full"
        />
      </FormField>

      <FormField label={i18n.t("sortOverrides.albumArtist")} for="album-tag-albumartistsort">
        <Input
          id="album-tag-albumartistsort"
          bind:value={
            () => fields.albumArtistSort.value ?? "", (v) => fields.albumArtistSort.set(v)
          }
          placeholder={mixedOr(fields.albumArtistSort.showsMixed)}
          {disabled}
          size="sm"
          class="w-full"
        />
      </FormField>

      <FormField label={i18n.t("sortOverrides.composer")} for="album-tag-composersort">
        <Input
          id="album-tag-composersort"
          bind:value={() => fields.composersort.value ?? "", (v) => fields.composersort.set(v)}
          placeholder={mixedOr(fields.composersort.showsMixed)}
          {disabled}
          size="sm"
          class="w-full"
        />
      </FormField>

      <FormField label={i18n.t("sortOverrides.genre")} for="album-tag-genresort">
        <Input
          id="album-tag-genresort"
          bind:value={() => fields.genresort.value ?? "", (v) => fields.genresort.set(v)}
          placeholder={mixedOr(fields.genresort.showsMixed)}
          {disabled}
          size="sm"
          class="w-full"
        />
      </FormField>
    </div>
  </details>
</div>
