# Demo library for the user guide

The user guide's screenshots show a small music library that is made up from scratch, so they can be published without showing anyone's real collection.

## What it is

Eight invented albums by invented artists (54 songs, about 870 MB), in the formats the guide talks about: FLAC, 24-bit/96 kHz FLAC, MP3, Ogg Vorbis and Opus. One album is a reissue with an original year, one is a compilation, one song is a lossy file re-encoded as FLAC so Audio health has something to flag, and the albums are mastered at different levels so loudness normalization has work to do.

## Licence

The audio is synthesized by `generate.ts` (no samples or recordings are used), the cover art is drawn by ImageMagick, and every artist, album and song name is invented. The generated files are dedicated to the public domain under CC0 1.0 (the script writes a `LICENSE.txt` beside them). The script is deterministic, so anyone can regenerate the same library.

## Make it

Needs `ffmpeg` and ImageMagick (`magick`) on the PATH.

```powershell
bun scripts/demo-library/generate.ts C:\Music
```

Use a short neutral path such as `C:\Music`: the Folders settings and the Watched folders panel show it in screenshots, so a path under your user profile would put your account name on screen.

## Turn it into a capture profile

1. Start a capture build (`docs/TESTING.md`, "Capture build flavor") in a throwaway profile (`scripts/throwaway-profile.ts`), add `C:\Music` as a library folder, and let it scan. Keep the profile folder.
2. Set `detect_tempo_and_key` and `verify_audio_integrity_and_provenance` to `true` in `app_state`, turn loudness normalization on (`UPDATE loudness_settings SET enabled = 1`), launch the profile again from a copy of its database, and leave it running until tempo, key, loudness and Audio health have finished for every song.
3. Copy the database with `VACUUM INTO` (a plain file copy misses the write-ahead log), together with its `covers` folder, beside each other.
4. Run `seed-stats.sql` on the copy (`sqlite3 demo.db < seed-stats.sql`). It adds ratings, play counts and about two months of play history, so Stats and Home have something to show.
5. Set `welcome_seen` and `walkthrough_completed` to `true` in `app_state`, so the first-launch screens stay away.

The screenshot tool in the `luminous-store` repository then takes `--db <that database>` and `--featured "Low Tide Morning|Kestrel & Moss|Salt Meadow"`.
