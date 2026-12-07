<script lang="ts">
  /**
   * Storybook-only page: Luminous's iconography system — Phosphor duotone defaults
   * via IconDefaults.svelte, single-tone glyph wrappers enforced by `single-tone-glyphs`,
   * domain icon components, and accessibility/colour conventions.
   */
  import {
    DiscIcon,
    FolderIcon,
    HeartIcon,
    ListBulletsIcon,
    MagnifyingGlassIcon,
    MusicNoteIcon,
    PlayIcon,
    QueueIcon,
    ShuffleIcon,
    SlidersHorizontalIcon,
    SpeakerHighIcon,
    UserIcon,
  } from "phosphor-svelte";
  import BoxSetDiscIcons from "../components/BoxSetDiscIcons.svelte";
  import MinusIcon from "../components/MinusIcon.svelte";
  import MoreIcon from "../components/MoreIcon.svelte";
  import PlaylistKindIcon from "../components/PlaylistKindIcon.svelte";
  import type { PlaylistCardThemeKind } from "../utils/playlistCardTheme";
  import PlusIcon from "../components/PlusIcon.svelte";
  import SocialIcon from "../components/SocialIcon.svelte";
  import XIcon from "../components/XIcon.svelte";

  const PHOSPHOR_SAMPLES = [
    { name: "Play", Icon: PlayIcon },
    { name: "Shuffle", Icon: ShuffleIcon },
    { name: "Queue", Icon: QueueIcon },
    { name: "MusicNote", Icon: MusicNoteIcon },
    { name: "Disc", Icon: DiscIcon },
    { name: "User", Icon: UserIcon },
    { name: "Folder", Icon: FolderIcon },
    { name: "Heart", Icon: HeartIcon },
    { name: "Sliders", Icon: SlidersHorizontalIcon },
    { name: "SpeakerHigh", Icon: SpeakerHighIcon },
    { name: "Search", Icon: MagnifyingGlassIcon },
    { name: "List", Icon: ListBulletsIcon },
  ] as const;

  const ICON_SIZES = [
    { label: "14 px (xs / inline)", size: 14 },
    { label: "16 px (sm / control)", size: 16 },
    { label: "20 px (md / nav)", size: 20 },
    { label: "24 px (lg / header)", size: 24 },
  ] as const;

  const PLAYLIST_KINDS: readonly PlaylistCardThemeKind[] = [
    "smart",
    "favourites",
    "most_played",
    "recently_added",
    "genre",
  ];
  const SOCIAL_PLATFORMS = ["bandcamp", "musicbrainz", "discogs", "lastfm", "wikipedia"] as const;
</script>

<div class="w-[56rem] max-w-full p-5 flex flex-col gap-8 bg-brand-main text-brand-text-primary">
  <p class="text-sm text-brand-text-secondary">
    Iconography sources: <code>src/lib/components/IconDefaults.svelte</code> (wraps the app shell
    and Storybook preview) and domain wrappers in <code>src/lib/components/</code>.
  </p>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Phosphor duotone defaults &amp; scale</h2>
      <p class="text-sm text-brand-text-secondary">
        <code>IconDefaults.svelte</code> sets <code>weight="duotone"</code> and
        <code>aria-hidden="true"</code> globally. Controls name the action; standalone
        meaning-bearing icons pass <code>aria-hidden=&#123;false&#125;</code> and an
        <code>aria-label</code>.
      </p>
    </div>

    <div class="grid gap-3 grid-cols-3 sm:grid-cols-6">
      {#each PHOSPHOR_SAMPLES as sample (sample.name)}
        <div
          class="p-3 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col items-center gap-2"
        >
          <sample.Icon size={22} class="text-brand-text-primary" />
          <span class="text-xs text-brand-text-secondary">{sample.name}</span>
        </div>
      {/each}
    </div>

    <div
      class="flex flex-wrap items-end gap-6 p-4 rounded-lg bg-brand-sidebar border border-brand-border"
    >
      {#each ICON_SIZES as item (item.size)}
        <div class="flex items-center gap-2">
          <MusicNoteIcon size={item.size} class="text-brand-accent-text" />
          <span class="text-xs text-brand-text-secondary tabular-nums">{item.label}</span>
        </div>
      {/each}
    </div>
  </section>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Single-tone glyph wrappers</h2>
      <p class="text-sm text-brand-text-secondary">
        Enforced by <code>single-tone-glyphs</code> (<code>bun run lint:ast</code>). Import these
        wrappers instead of raw <code>phosphor-svelte</code> glyphs so utility marks stay crisp without
        duotone fills.
      </p>
    </div>

    <div class="grid gap-3 sm:grid-cols-4">
      <div
        class="p-3 rounded-lg bg-brand-sidebar border border-brand-border flex items-center gap-3"
      >
        <PlusIcon size={20} class="text-brand-text-primary shrink-0" />
        <div>
          <code class="text-xs block">PlusIcon</code>
          <span class="text-xs text-brand-text-secondary">weight="regular"</span>
        </div>
      </div>
      <div
        class="p-3 rounded-lg bg-brand-sidebar border border-brand-border flex items-center gap-3"
      >
        <MinusIcon size={20} class="text-brand-text-primary shrink-0" />
        <div>
          <code class="text-xs block">MinusIcon</code>
          <span class="text-xs text-brand-text-secondary">weight="regular"</span>
        </div>
      </div>
      <div
        class="p-3 rounded-lg bg-brand-sidebar border border-brand-border flex items-center gap-3"
      >
        <XIcon size={20} class="text-brand-text-primary shrink-0" />
        <div>
          <code class="text-xs block">XIcon</code>
          <span class="text-xs text-brand-text-secondary">weight="regular"</span>
        </div>
      </div>
      <div
        class="p-3 rounded-lg bg-brand-sidebar border border-brand-border flex items-center gap-3"
      >
        <MoreIcon class="w-5 h-5 text-brand-text-primary shrink-0" />
        <div>
          <code class="text-xs block">MoreIcon</code>
          <span class="text-xs text-brand-text-secondary">weight="bold"</span>
        </div>
      </div>
    </div>
  </section>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Domain &amp; brand icons</h2>
      <p class="text-sm text-brand-text-secondary">
        Purpose-built components for playlist kinds, multi-disc box sets, and external artist links.
      </p>
    </div>

    <div class="grid gap-4 sm:grid-cols-3">
      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-3">
        <span class="label-heading text-brand-text-secondary">PlaylistKindIcon</span>
        <div class="flex flex-wrap items-center gap-3">
          {#each PLAYLIST_KINDS as kind (kind)}
            <PlaylistKindIcon {kind} sizeClass="w-5 h-5" />
          {/each}
        </div>
      </div>

      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-3">
        <span class="label-heading text-brand-text-secondary">BoxSetDiscIcons</span>
        <div class="flex items-center gap-4 text-brand-text-primary">
          <BoxSetDiscIcons discCount={2} size="sm" />
          <BoxSetDiscIcons discCount={4} size="md" />
        </div>
      </div>

      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-3">
        <span class="label-heading text-brand-text-secondary">SocialIcon</span>
        <div class="flex flex-wrap items-center gap-3 text-brand-text-primary">
          {#each SOCIAL_PLATFORMS as platform (platform)}
            <SocialIcon {platform} size={18} />
          {/each}
        </div>
      </div>
    </div>
  </section>
</div>
