---
description: Cleanup rust code
---

You will clean up the Rust code in `crates/`, `services/`, and `tooling/`.

From the repository root, run the following commands in order:
1. `just rust prepare-db`
1. `just rust clippy`
1. `just check`  
1. `just rust fmt`

Note: If any of the above tests fail make sure to always run `just rust fmt` after any code is updated

If any command fails surface that failure to the user and do not continue running commands.
