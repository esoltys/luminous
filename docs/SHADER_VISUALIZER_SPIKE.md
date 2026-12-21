# Shader-based visualizer presets: spike findings (#2862)

**Recommendation: go, with a JS/WebGL engine in an optional add-on pack (option B below).** A permissive MIT engine
runs MilkDrop-style presets in the webview, costs about a millisecond a frame in the one test run, and needs no
second render surface. Two things must be settled in the follow-up before it ships: the licence of the presets
themselves, and a security decision about where the engine's code runs (see [Open risks](#open-risks)).

## What was and was not measured

| Done | Not done |
| --- | --- |
| Licence check of the engine, its dependencies and the preset pack (registry metadata and shipped `LICENSE` files) | Any in-app run: a real Luminous window, WebView2, the add-on sandbox |
| Read the engine's source for its audio input, output surface, preset loading and failure behaviour | Option A (native renderer): dropped on licence and packaging grounds, not prototyped |
| Frame time in a standalone page with synthetic PCM, in the Browser pane (Chromium, ANGLE/D3D11, RTX 3060) | Integrated GPUs, macOS, Linux and Flatpak |
| Failure behaviour for bad preset data | GPU memory, startup of a real pack, the 96×28 playbar slot |

The numbers are a lower bound from a fast discrete GPU. Treat them as "viable", not as a budget.

## Options compared

| | A. Native renderer (e.g. projectM) | B. JS/WebGL engine in the webview (Butterchurn) | C. Clean-room renderer |
| --- | --- | --- | --- |
| Licence | LGPL-2.1 | MIT | Ours |
| Preset compatibility | Highest (reads `.milk` files) | High for converted presets, not raw `.milk` | Lowest |
| Pixels reach the app | Child GPU surface layered with the webview, different per platform | The engine renders in WebGL and copies into a 2D canvas, so it fits the existing host | Whatever we build |
| Base install | Grows (native library, CI) | Unchanged; the pack carries about 0.25 MB of minified engine | Unchanged |
| Store fit | Unknown, leaning no (see matrix) | Fine: it is data and script | Fine |
| Effort | Medium, plus platform work per OS | Low to medium | High. Rough estimate: months. It needs a preset-equation compiler, a shader pipeline and a renderer; the engine alone is about 13,000 lines before its dependencies |

**Option A is not viable for the Store build** unless the LGPL swap question is answered yes (matrix). **Option C is
the fallback** if the preset licence question below blocks a bundled pack but user-supplied presets are still wanted.

## Licence matrix

Checked 2026-12-21 against the npm registry and each package's shipped `LICENSE`.

| Component | Licence | How shipped | What we owe | Store-compatible |
| --- | --- | --- | --- | --- |
| Butterchurn 3.0.0-beta.5 (engine) | MIT | Script in the add-on pack | Keep the copyright notice and licence text in About credits and shipped notices. The bundled `dist` file carries no notice header, so we add it | Yes |
| `eel-wasm` 0.0.16 | MIT | Bundled into the engine | Notice, as above | Yes |
| `ecma-proposal-math-extensions` 0.0.2 | MIT | Bundled | Notice | Yes |
| `@assemblyscript/loader` 0.17.11 | Apache-2.0 | Bundled | Notice and licence text; keep any NOTICE file | Yes |
| Embedded texture images inside the engine (cloud textures) | Not stated | Inline in the engine | Find the origin and licence | Unknown |
| `butterchurn-presets` 3.0.0-beta.4 (504 converted presets; 107 in its base set) | Package says MIT | Data | The MIT grant is the converter's. The presets are community works by many named authors (`_Geiss`, `$$$ Royal`, and others) with no per-preset licence | **Unknown** |
| projectM (A) | LGPL-2.1 | Would be a native DLL | Licence text, source offer, and a way for the user to swap the library | Unknown, leaning no. A signed MSIX is read-only to the user and I did not read the Store terms or test a swap. If a swap is not possible the route is closed |
| projectM preset collections | Repository reports no licence | Data | Per-preset check | Unknown |
| `milkdrop-preset-converter` (raw `.milk` to JSON) | MIT | Would be an offline tool | Notice if shipped | Yes, but its own dependencies are unchecked |

**Dropped:** nothing is dropped outright. The embedded textures and every bundled preset stay "unknown" until the
follow-up resolves them. If an origin cannot be found, that texture is replaced rather than shipped.

**Viable:** B and C. A only if a Store-safe swap is demonstrated. `deny.toml` needs no change for B, because the
engine is an npm bundle inside the pack and not a Rust dependency.

## Findings for option B

**Audio.** The engine takes three arrays of 1,024 unsigned bytes (mono, left, right) through `render({ audioLevels })`
and needs no Web Audio node: `createVisualizer(null, canvas, opts)` works. It computes its own FFT. It assumes
44.1 kHz when no audio context exists, so band edges are right only if we feed it 44.1 kHz-equivalent samples.

**The existing `scope` feed is not enough.** A `ScopeFrame` holds at most 512 L/R pairs per frame, thinned evenly
from everything that played in about 33 ms (`MAX_POINTS` in `crates/luminous-audio/src/scope.rs`). That is
roughly 15 kHz effective sampling with no anti-aliasing, and the samples are not contiguous. Fed to an FFT, the
spectrum axis would be compressed and aliased. This is analysis of the code, not a measurement. A new `pcm` feed is
cleaner than stretching `scope`: the last 1,024 contiguous samples per channel from the same stereo ring, averaged
down to a 44.1 kHz equivalent when the device rate is higher, converted to bytes. The ring already holds about 340 ms
at 384 kHz and the output callback is unchanged, so the allocation-free audio-thread rule is untouched.

**Output surface.** This overturns the earlier assumption that the preset type needs a second render surface. Butterchurn 3
renders in its own offscreen WebGL2 canvas and then `drawImage`s the result into a 2D canvas. A preset can therefore
keep `render(ctx, …)`: call the engine, then draw its canvas into `ctx`. No change to `VisualizerInstance` is needed.

**Cost (synthetic PCM, RTX 3060, Browser pane).**

| Size | Per frame, 6 presets (ms, forced sync) |
| --- | --- |
| 640×360 | 0.4 to 1.3 |
| 1280×720 | 0.3 to 1.1 |
| 1920×1080 | 0.3 to 1.0 |

Per-frame JavaScript time on the first five presets at 1280×720 was a median of 1.2 to 1.9 ms (p95 up to 2.5 ms)
with one 11 ms first-frame outlier. Engine creation took 207 ms for the first visualizer. JS heap was 13 MB with
the engine idle and about 35 MB after several visualizers. The loop already pauses when the window is hidden, and the
host caps full-size drawing at 60 fps. Resolution barely changed the numbers, so I do not trust the GPU part of them:
a real GPU timer query in-app is the first thing to do in the follow-up.

**Idle cost with the visualizer closed.** By construction, not measured: the engine is imported lazily, no
instance exists until a shader preset is selected, and the host acquires a feed only while the selected preset lists
it in `needs` and releases it afterwards (`VisualizerCanvas.svelte`). Verify in-app that CPU stays at baseline.

**Presets and failure.** A malformed preset makes `loadPreset` reject with a catchable `TypeError`, and the
visualizer still renders afterwards. The host can therefore show "this preset could not be loaded", skip to the next
and keep the previous frame. The `converted` JSON format is what loads; raw `.milk` files need the offline
converter, so a user folder holds converted presets in the first version.

## Open risks

1. **Preset licensing (blocks a bundled pack).** Ship no presets in the base app. A downloadable pack needs
   redistribution permission from the authors, or a curated subset with a stated licence. Users can always load their own.
2. **Where the engine's code runs.** Add-ons today run in a sandboxed iframe with no Tauri IPC and a CSP with no `eval`
   (`crates/luminous-addons/src/lib.rs`). Butterchurn 3 compiles preset equations with `WebAssembly.compile`, which
   needs `'wasm-unsafe-eval'` (not `'unsafe-eval'`). It also still contains a `new Function` path for presets
   supplied as JavaScript, which I did not exercise or rule out. The safer design keeps the engine in the sandboxed
   iframe, with PCM sent by `postMessage` (about 3 KB per frame) and the iframe drawn over the immersive stage. The
   playbar slot would then show a still. The alternative, running the engine in the main webview, gives up the sandbox.
   **Decided (owner, 2026-12-21): keep the engine in the sandboxed iframe, and show a static image in the playbar slot
   for these presets.** The CSP for this pack may add `'wasm-unsafe-eval'` and nothing broader.
3. **Raw `.milk` files** are not supported without the converter.
4. **Frame cost on weaker GPUs** is unknown; the follow-up should measure on an integrated GPU and cap the frame rate.

## Follow-up

File one implementation issue covering: the `pcm` feed in `luminous-audio` with tests; the add-on pack and its
sandbox or CSP decision; the shader `VisualizerPreset` with lazy loading and the failure state; the user preset folder;
notices in About and the shipped notices; and the in-app measurements listed above.

## How the numbers were produced

A throwaway page loaded Butterchurn 3.0.0-beta.5 and 107 presets from `butterchurn-presets` 3.0.0-beta.4, fed
synthetic stereo PCM through `render({ audioLevels })`, and timed 60 back-to-back frames per preset after a forced
pixel read. The harness is not part of this change.
