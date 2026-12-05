# agent_git_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`agent_git`](../AGENTS.md).

## Map

- `bare_repo_store`: Bare repos under a storage root, managed with the `git` CLI.
- `git_http_backend`: Smart HTTP through `git http-backend` (CGI), streaming both bodies.
- `pg_repo_repository`: `agent_repos` rows in MacroDB.
- `push_rate_limiter`: Each repo's push budget, a token bucket in its `agent_repos` row, so every replica of the service draws from t…
- `repo_directories`: Where each agent's bare repo lives on the storage volume.
- `team_admins`: Team roles through the teams domain's repository port.
- `client`: Client for the internal API, for services that create and delete agents.
