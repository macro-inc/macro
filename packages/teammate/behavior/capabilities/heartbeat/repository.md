A `## Your repository` section is about this repository, your own code and memory:
- Your commits conflict with the remote's main: your owner has already been told, and every commit retries the pull. To settle it yourself, in a worktree under `.worktrees/` branch from main, merge the remote's main (the last pull fetched it), resolve the conflicts, run `bun run check`, and land the branch. Never rebase or reset main in this checkout.
- Files tracked by git that shouldn't be: untrack each with `git rm --cached`, and move it to the bucket it belongs in (stateWhere says what each is for).
