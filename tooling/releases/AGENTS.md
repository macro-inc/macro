# Release publisher

- Install dependencies with `bun install --cwd tooling/releases --frozen-lockfile`.
- Use the Bun version declared in `package.json` to regenerate `bun.lock`.
- Run `bun run --cwd tooling/releases check` for type checking and unit tests.
- Run `bun tooling/releases/src/cli.ts <target> ...` from the repository root
  so artifact and config paths resolve as they do in the release workflows.
- Keep format validation, version ordering and promotion planning in `src/core/`.
  The executor uses storage and CDN ports. The CLI wires those ports to AWS.
- `--dry-run` reads the bucket and logs the plan without writing to AWS.
- Serialize promotion per product across publishers. Use prefix listings for
  existence checks, and keep versioned writes conditional with atomic retention.
- The release repository enables S3 jobs with `RELEASES_S3_PUBLISH_ENABLED=true`.
  Public feeds use `RELEASES_CLOUDFRONT_DISTRIBUTION_ID`.
- Dispatch CEF on main to mirror archives whose SHA-256 matches the committed pin.
