# github_pull_requests_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`github_pull_requests`](../AGENTS.md).

## Map

- `pg_github_pull_request_repo`: PostgreSQL storage for the typed columns of GitHub pull requests.
- `s3_patch_store`: Pull request patches in S3, one object per base and head under `pull-requests/`.
