# github_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`github`](../AGENTS.md).

## Map

- `code_review_stack`: Complete native stack reads for installation-authorized background sync.
- `github_auth_client`: Github FusionAuth implementation of the `Auth` port.
- `github_oauth_client`: Github Oauth Client implementation of the `GithubOauth` port.
- `github_sync_client`: Github Sync Client implementation of the `GithubSyncClient` port.
- `pg_github_repo`: PostgreSQL implementation of the `GithubRepo` port.
- `pg_github_sync_repo`: PostgreSQL implementation of the `GithubSyncRepo` port.
- `pg_installation_claims`: Installation claims read from MacroDB.
- `pull_request_diff`: Read a GitHub pull request's metadata and its diff with a repository-scoped App token.
- `pull_request_images`: Read a pull request's attachment images through the signed URLs in a body's rendered HTML, and linked repository files through the contents API, with a repository-scoped App token.
- `pull_request_metadata`: Shared GitHub pull request metadata fetcher.
- `throttling`: Tells GitHub throttling from a real refusal.
- `connection_gateway_realtime`: Forward saved PR entities through the connection gateway.

## Checks

The sync client resolves task-comment URLs from the deployment environment and
frontend port on each request; keep the production, development, and local URL
behavior unchanged.
