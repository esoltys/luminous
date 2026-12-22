# Third-Party Notices

Luminous includes the following third-party libraries, icons, and fonts. See [CREDITS.md](CREDITS.md) for non-code acknowledgements, translators, external services, and inspirations.

## Core Framework & Storage

- **Backend Architecture**: [Rust](https://www.rust-lang.org/) & [Tauri v2](https://tauri.app/)
- **Frontend Architecture**: [Svelte 5 (Runes)](https://svelte.dev/) & [TypeScript](https://www.typescriptlang.org/)
- **Database Engine**: [SQLite](https://sqlite.org/) via `rusqlite` & `r2d2`
- **UI Framework & Styling**: [Tailwind CSS v4](https://tailwindcss.com/)

## Icons & Typography

- **Icons**: [Phosphor Icons](https://phosphoricons.com/) (`phosphor-svelte`, MIT) and [Simple Icons](https://simpleicons.org/) (`simple-icons`, CC0 1.0)
- **Flags**: [circle-flags](https://github.com/HatScripts/circle-flags) by HatScripts (MIT)
- **UI Typeface**: [Fira Sans](https://github.com/bBoxType/FiraSans) by Carrois Apostrophe and Erik Spiekermann (SIL Open Font License 1.1)
- **Display Typeface**: [Expose](https://www.fontshare.com/fonts/expose) by Indian Type Foundry

## Audio Engine & Signal Processing

- **Audio Decoding**: [Symphonia](https://github.com/pdeljanov/Symphonia)
- **Audio Output**: [CPAL (Cross-Platform Audio Layer)](https://github.com/RustAudio/cpal)
- **Loudness Analysis**: `bs1770` (EBU R128 / ITU BS.1770 loudness measurement)
- **Spectrum Analysis & Band Waveforms**: [rustfft](https://github.com/ejmahler/RustFFT)
- **Playback Speed (pitch-preserving time-stretch)**: [wsola](https://crates.io/crates/wsola)

## Visualizer engine add-on

The optional Visualizer engine add-on, distributed through the Microsoft Store, includes these libraries. Their licence texts ship inside the add-on.

- **Preset engine**: [Butterchurn](https://github.com/jberg/butterchurn) (MIT), with `eel-wasm` (MIT), `ecma-proposal-math-extensions` (MIT) and `@assemblyscript/loader` (Apache-2.0)
- **Preset file parsing**: [milkdrop-preset-utils](https://github.com/jberg/milkdrop-preset-utils) (MIT) and [Lodash](https://lodash.com/) (MIT)
- **Preset shader translation**: [hlslparser](https://github.com/unknownworlds/hlslparser) (MIT), as maintained in [projectM](https://github.com/projectM-visualizer/projectm/tree/master/vendor/hlslparser)

## Metadata & Tagging

- **Tag Reading & Writing**: [lofty](https://github.com/Serial-Scanner/lofty-rs) (FLAC, ID3, MP4, Ogg Vorbis, WAV metadata)
