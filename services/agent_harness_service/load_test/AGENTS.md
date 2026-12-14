# load-test

The retained legacy cognition load-test CLI, not a deployed service. Its API
base points at the harness's `/cognition` surface; the WebSocket scenarios
predate the current POST stream API.

- Check: `just rust-check -p load-test`.
- Never run it against hosted environments without explicit permission.
