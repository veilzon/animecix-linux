# Agent instructions

## Waiting and polling

Never use `sleep` + re-check loops to wait for background work.

If waiting is unavoidable:

- GitHub Actions: run `gh run watch <run-id> --exit-status` (it blocks until completion), then check once.
- Files: use `inotifywait -e close_write,moved_to <dir>` once.
- Otherwise: end the turn and continue when the background result arrives.

Do not repeatedly ask for the same status. A single check after a blocking wait is enough.

## Release notes and changelogs

CHANGELOG.md, the in-app changelog popup (`changelog_items` in
`src/app.rs`), README feature bullets and GitHub release notes are
**end-user facing**. Write only what the end user can see or experience:
features, visible fixes, and behavior changes.

Never put internal implementation details in release notes:

- tokens, secrets, env vars, config file paths, or how credentials are embedded;
- build/packaging mechanics (compile-time injection, CI steps, cache keys, checksums);
- worker/infra details (endpoint names like `/warm`, R2/HF mechanics, cron parts);
- internal logging/diagnostics, commit history, or agent-to-agent arrangements.

Describe the user-visible benefit instead (e.g. "episodes start faster
the second time" — not how warming works under the hood). If a change
has no user-visible effect, leave it out of the notes entirely.
