# About Luminous Music Player

Created by [Eric Soltys](https://esoltys.github.io/), a Canadian software developer and hobbyist creating art and music in the BC Kootenays.

---

## Currently Integrated Tech Stack & Libraries

### Core Framework & Storage
- **Backend Architecture**: [Rust](https://www.rust-lang.org/) & [Tauri v2](https://tauri.app/)
- **Frontend Architecture**: [Svelte 5 (Runes)](https://svelte.dev/) & [TypeScript](https://www.typescriptlang.org/)
- **Database Engine**: [SQLite](https://sqlite.org/) via `rusqlite` & `r2d2`
- **UI Framework & Styling**: [Tailwind CSS v4](https://tailwindcss.com/)
- **Icons**: [Phosphor Icons](https://phosphoricons.com/) and [Simple Icons](https://simpleicons.org/)
- **Flags**: [circle-flags](https://github.com/HatScripts/circle-flags) by HatScripts (MIT)
- **Typography**: [Fira Sans](https://github.com/bBoxType/FiraSans) by Carrois Apostrophe and Erik Spiekermann (SIL Open Font License 1.1)

### Audio Engine & Signal Processing
- **Audio Decoding**: [Symphonia](https://github.com/pdeljanov/Symphonia)
- **Audio Output**: [CPAL (Cross-Platform Audio Layer)](https://github.com/RustAudio/cpal)
- **Loudness Analysis**: `bs1770` (EBU R128 / ITU BS.1770 loudness measurement)
- **Spectrum Analysis & Band Waveforms**: [rustfft](https://github.com/ejmahler/RustFFT)
- **Playback Speed (pitch-preserving time-stretch)**: [wsola](https://crates.io/crates/wsola)

### Metadata & Tagging
- **Tag Reading & Writing**: [lofty](https://github.com/Serial-Scanner/lofty-rs) (FLAC, ID3, MP4, Ogg Vorbis, WAV metadata)

### External APIs & Web Services (Active)
- **Synced Lyrics**: [LRCLIB](https://lrclib.net/), [NetEase Cloud Music](https://music.163.com/), and [Lyrics.ovh](https://lyricsovh.docs.apiary.io/)
- **Cover Art Fallback**: [iTunes Search API](https://performance-partners.apple.com/)

---

## Planned Web Integrations (v2.0 Milestone)

The following 3rd-party services are planned for implementation in the **v2.0 Web Release**:
- **Scrobbling & Play History**: [ListenBrainz](https://listenbrainz.org/) ([#83](https://github.com/esoltys/luminous/issues/83))
- **Metadata Resolution**: [MusicBrainz](https://musicbrainz.org/) ([#23](https://github.com/esoltys/luminous/issues/23))
- **Reviews & Community Ratings**: [CritiqueBrainz](https://critiquebrainz.org/), [Wikipedia API](https://en.wikipedia.org/api/rest_v1/), and [TheAudioDB](https://www.theaudiodb.com/) ([#23](https://github.com/esoltys/luminous/issues/23))

---

## Display Typeface

- [Expose](https://www.fontshare.com/fonts/expose) by Indian Type Foundry

---

## Translations

- **Italian**: original translation by [giallorosso84](https://github.com/giallorosso84)

---

## Influences & Recommended Music Players

Inspired by open-source and indie media players:
- **[Audacious Media Player](https://audacious-media-player.org/)** (Open Source)
- **[Strawberry Music Player](https://www.strawberrymusicplayer.org/)** (Open Source)
- **[Elisa Music Player](https://apps.kde.org/elisa/)** (KDE / Open Source)
- **[MusicBee Music Manager](https://www.getmusicbee.com/)** (Indie)
