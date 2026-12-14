# github_pull_requests_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`github_pull_requests`](../AGENTS.md).

## Map

- `axum_router`: Axum router for GitHub pull request endpoints.
- `changes_router`: Axum routes serving a GitHub pull request's changes, merged beside the pull request routes.
- `images_router`: Axum route serving a GitHub pull request's images (attachments, and files of its repository a body links to), read with the viewer's GitHub access, merged beside the pull request routes.
