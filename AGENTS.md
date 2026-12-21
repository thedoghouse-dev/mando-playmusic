# Mando Play Music project continuity

At the start of each project conversation, read [HANDOFF.md](HANDOFF.md) and check
`git status -sb` and `git log -3 --oneline`. Compare the notes with the working tree,
including untracked files. Preserve work already in progress.

**Rust Native is the primary application.** Default to `native/` for new features,
fixes, tests, builds and releases when the user says "Mando" or "the app".
Start with [the Native guide](native/README.md) and `native/Cargo.toml`.

Keep Electron as a legacy reference for behavior and feature comparisons.
Only target Electron or the browser player when requested. See the
[root README](README.md) for those workflows. Native builds embed JavaScript
from the root dependencies. Check `native/src/bridge.rs` before removing them.

For Native desktop validation, use an isolated LOCALAPPDATA and generated audio.
Rebuild without the smoke feature before packaging. Compare the installer payload
with the standalone and refresh checksums if a tracked package changes.

Before finishing work that changes project state or decisions, refresh HANDOFF.md.

- Date the snapshot and identify the affected player and files.
- Record what changed, why, and any explicit user decisions. Distinguish suggestions
  from agreed plans and local builds from published releases.
- After a push, verify the remote branch and record the pushed checkpoints
  in HANDOFF.md. Track release publication separately.
- Record checks run, outcomes, skipped checks, and the next concrete step or blocker.
- Replace obsolete status. Keep durable decisions and link to longer documentation.
  Leave out secrets, personal library paths, and chat transcripts.

Keep the handoff useful across sessions without requiring a chat history.
