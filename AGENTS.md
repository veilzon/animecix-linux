# Agent instructions

## Waiting and polling

Never use `sleep` + re-check loops to wait for background work.

If waiting is unavoidable:

- GitHub Actions: run `gh run watch <run-id> --exit-status` (it blocks until completion), then check once.
- Files: use `inotifywait -e close_write,moved_to <dir>` once.
- Otherwise: end the turn and continue when the background result arrives.

Do not repeatedly ask for the same status. A single check after a blocking wait is enough.
