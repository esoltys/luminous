# How to build Luminous

Build and run Luminous from source on Linux or Windows. To just install the app, see [Quick Install](../README.md#quick-install).

## Set up Linux (Ubuntu/Debian, Arch/CachyOS)

1. Install the build tools and the GTK, WebKit, ALSA and SSL development headers.

    Ubuntu/Debian:

    ```bash
    sudo apt update
    sudo apt install -y build-essential curl wget file libssl-dev libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev pkg-config cmake
    ```

    Arch/CachyOS:

    ```bash
    sudo pacman -S --needed base-devel curl wget file openssl gtk3 webkit2gtk-4.1 libappindicator-gtk3 librsvg pkg-config alsa-lib cmake
    ```

2. Install Bun, the JavaScript runtime and package manager:

    ```bash
    curl -fsSL https://bun.sh/install | bash
    ```

3. Install the Rust toolchain:

    ```bash
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
    ```

## Set up Windows

1. Install the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/). Select the **Desktop development with C++** workload and make sure the MSVC C++ build tools are checked.
2. Install Bun and Rust:

    ```powershell
    winget install Oven-sh.Bun Rustlang.Rustup
    ```

## Run the development server

```bash
bun install
bun run tauri dev
```

## Run the tests and checks

Run the type checks, lints and architecture rules that CI enforces:

```bash
bun run check
bun run lint:ast
```

Run the frontend tests (Vitest):

```bash
bun run test:run
```

Run the backend unit and integration tests (Rust):

```bash
cargo test --workspace
```

For manual testing and test design rules, see [Testing](TESTING.md). See also [Performance](performance/README.md), [Troubleshooting](TROUBLESHOOTING.md) and [CI](CI.md).

## Build a production bundle

Production bundles include updater artifacts, which must be signed. [Create a signing key](#create-an-updater-signing-key) first.

```bash
bun run tauri build
```

On Linux this produces `.deb`, `.rpm` and AppImage files.

## Create an updater signing key

`tauri.conf.json` sets `bundle.createUpdaterArtifacts` to `true`, so `bun run tauri build` signs every bundle and fails without a signing key in the environment. Official releases are signed with a repository secret (see [`release.yml`](../.github/workflows/release.yml)). For local builds you need your own keypair.

1. Generate a keypair. You are prompted for a password, or pass `--ci` to skip it.

    ```bash
    bunx tauri signer generate -w ~/.tauri/luminous.key
    ```

    This writes the private key to `~/.tauri/luminous.key` and prints the public key.

2. Set the private key and its password as environment variables.

    Linux:

    ```bash
    export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/luminous.key)"
    export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="your-password"
    ```

    Windows (PowerShell):

    ```powershell
    $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw "$HOME\.tauri\luminous.key"
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "your-password"
    ```

3. Run `bun run tauri build`.

Your key won't match the `updater.pubkey` in `tauri.conf.json`, so a local build can't verify updates signed by the official release key, and the reverse. That only matters if you are testing the updater.

## Environment variables

None are needed for `bun run tauri dev`. Set them in your shell before building. The app and build never read a `.env` file (the test-flight skill sources one into the shell; see [`.env.example`](../.env.example)). The API keys are compiled in when set at build time and can also be overridden at runtime. A key entered in the app's Settings takes priority over both.

| Variable | Used for | If unset |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Signing updater artifacts in `bun run tauri build` (read by the Tauri CLI) | The build fails; see [Create an updater signing key](#create-an-updater-signing-key) |
| `FANART_API_KEY` | fanart.tv artist images | fanart.tv images are unavailable unless a key is entered in Settings |
| `LASTFM_API_KEY`, `LASTFM_API_SECRET` (both required) | Last.fm scrobbling | Last.fm is unavailable until a key and secret are entered in Settings. Luminous ships no key of its own |
