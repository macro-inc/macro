# agent_git_integration_tests

The HTTP integration tests compose the actual agent Git router, storage, and
authorization adapters. They cover brain migrations, repository creation spans,
and Git smart HTTP.

Run `just rust-test -p agent_git_integration_tests` with `git` on `PATH`,
`SQLX_OFFLINE` unset, and `DATABASE_URL` pointing to an isolated local MacroDB.
