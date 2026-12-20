## Summary
<!-- What changed and why. Link the issue this addresses, e.g. "Addresses #86" or "Fixes #71". All PRs require a tracked issue, except chore PRs where an issue is optional. -->

## Implementation Notes
<!-- Anything a reviewer should know: key files/components touched, design decisions, tradeoffs, or things intentionally left out of scope. -->

## Test Plan
<!-- How this was verified. Check what applies, add commands/output where useful. -->
- [ ] `bun run check` (svelte-check)
- [ ] `bun run test -- --run` (frontend)
- [ ] `cargo test` (src-tauri, if Rust changed)
- [ ] Manually verified in the app (describe what you did)

## Screenshots
<!-- For UI changes, before/after screenshots or a short clip. Delete this section if not applicable. -->

## Checklist
- [ ] No unrelated changes bundled in
- [ ] Storybook stories (`<Name>.stories.svelte`) created/updated for new components, variants, or visual modes (if UI changed)
- [ ] Docs/screenshots updated if user-facing behavior changed (see `docs/TESTING.md` "Scene screenshots")
