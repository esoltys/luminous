<p align="center">
  <img width="150" height="150" src="app-icon.png" alt="Luminous">
</p>

<h1 align="center">Luminous</h1>
<p align="center">Your personal home for the music you already own.</p>
<p align="center">
  <a href="https://esoltys.dev/luminous/"><strong>Luminous Homepage</strong></a> &middot;
  <a href="https://esoltys.dev/luminous/storybook/"><strong>Component Library</strong></a>
</p>

<p align="center">

[![Rust](https://img.shields.io/badge/Rust-ea4335?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri](https://img.shields.io/badge/Tauri-24c8db?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app)
[![TypeScript](https://img.shields.io/badge/TypeScript-3178c6?style=flat-square&logo=typescript&logoColor=white)](https://www.typescriptlang.org)
[![Svelte](https://img.shields.io/badge/Svelte-ff3e00?style=flat-square&logo=svelte&logoColor=white)](https://svelte.dev)

</p>

Luminous is a fast, local-first player for your own audio library. Built for anyone who wants the convenience of a modern streaming app without giving up ownership of their music. Turn a folder of files into a library you'll enjoy browsing and listening to.

**[Issues](https://github.com/esoltys/luminous/issues)** - file a bug report or a feature request

**[r/LuminousMusicPlayer](https://www.reddit.com/r/LuminousMusicPlayer/)** - announcements, general discussion, Q&A

## Quick Install

[<img src="https://get.microsoft.com/images/en-us%20dark.svg" width="200"/>](https://apps.microsoft.com/detail/9PNQ2NFSQ7XW?launch=true&mode=full)

| Platform    | Download |
| ----------- | -------- |
| **Windows** | [Microsoft Store](https://apps.microsoft.com/detail/9PNQ2NFSQ7XW) (recommended — installs and updates automatically)<br>[.exe / .msix](https://github.com/esoltys/luminous/releases/latest) (manual/sideloaded install)<br>[Portable .zip](https://github.com/esoltys/luminous/releases/latest) (no install; keeps your library and settings in a `data` folder beside the app) |
| **Linux**   | [.deb / .rpm / Flatpak](https://github.com/esoltys/luminous/releases/latest) for your distro<br>[AppImage](https://github.com/esoltys/luminous/releases/latest) (runs on any distro; add an empty `portable` file beside it for portable mode) |

## Features

- **Library & curation**: indexes local folders with instant search (including `field:value` syntax like `genre:rock` and `country:` saved as smart playlists), portable mode, duplicate comparison and merging, fake FLAC (provenance) and corrupt file detection, and a Curation shelf for missing artwork or tracks
- **Files & portable devices**: column-based Files view for browsing local folders, media servers and devices side by side; sync albums, artists or playlists to USB players, SD cards and MTP/Android devices with format conversion and size-fit markers
- **Playback**: gapless MP3, FLAC, Opus, WAV and more; bit-perfect output (WASAPI exclusive on Windows, direct ALSA on Linux, ASIO on Windows) with native sample-rate switching; playback speed control; 10-band graphic and 20-band parametric EQ with AutoEq headphone profiles remembered per device
- **Internet radio**: built-in Radio Browser directory and search, custom stations by URL, HLS and HE-AAC streams, live now-playing metadata, auto-updating genre station lists, and stations currently playing your track
- **Visualizers**: immersive visualizer and playbar mini-view with Voxel Spectrum & Waterfall, Spectrogram, Stereo Vectorscope (correlation, loudness and true-peak meters), VU Meter, and Salmon Run presets
- **Remote sources**: OpenSubsonic servers (Navidrome, Gonic, …) and WebDAV, synced into the same library
- **Playlists**: smart, auto (decades, genres, BPM, country, language) and two-way synced File playlists, Song and Artist Radio built from your own library, custom genre hierarchies and genre aliases
- **Artist and album pages**: filled in from MusicBrainz and fanart.tv, with an info sidebar for whatever you're viewing
- **Lyrics**: time-synced line by line or word by word, with inline editing and a miniplayer
- **Tagging and organizing**: tag editor for single or bulk edits (with tag history and MusicBrainz Picard handoff), tempo and key detection, and automatic file organization from your own naming template
- **Loves, ratings and stats**: 1–5 stars and loves synced with ListenBrainz, Last.fm scrobbling, listening streaks and top artists
- **Themes, fullscreen and languages**: preset and cover-art-driven themes, fullscreen mode (`Ctrl+Shift+F` / `F11`), and 11 languages

See the [release notes](https://github.com/esoltys/luminous/releases) for what's new in each version.

---

## Building from source

[How to build Luminous](docs/BUILDING.md) covers setting up Linux or Windows, running the app and its tests, and making a signed production bundle.

---

## Contributing

Luminous doesn't take pull requests — it's a hobby project I enjoy working on in my spare time. If you run into a bug or have an idea, [open an issue](https://github.com/esoltys/luminous/issues) describing it, or drop by [r/LuminousMusicPlayer](https://www.reddit.com/r/LuminousMusicPlayer/) for general discussion.

To report a security vulnerability privately, see [SECURITY.md](SECURITY.md) — please do not open a public issue.

[MIT License](LICENSE), © Eric James Soltys. The Luminous name, iconography, and visual branding are **not** covered by the MIT License; see [NOTICE](NOTICE) and the [Trademark Policy](TRADEMARKS.md) for permitted use and rebranding requirements. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party libraries and assets bundled in Luminous, and [CREDITS.md](CREDITS.md) for acknowledgements and thanks.
