# Core dependency graph fixture

`core_metadata.json` is Cargo format-version 1 metadata generated offline
from nine local packages, with its absolute workspace root normalized to
`/fixture`. The four vendor packages are excluded from workspace membership
so Guppy treats them as external dependencies. They contain no I/O code.

`demo_core` enables optional SQLx and Tokio features and has an AWS build
dependency. Its platform dependency also reaches SQLx. `clean_core` reaches
SQLx only through an unfollowed domain or dev dependency; reqwest is reachable
only through dev dependencies or the ignored workspace-hack. The resolver test
checks the actual feature graph before checking the forbidden dependencies.
