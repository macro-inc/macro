---
name: qualifier
description: Read or write Qualifier code-quality annotations when explicitly requested.
---

# Qualifier

Run `qualifier agents` for CLI guidance. Use `just qual review` to find
annotations whose source spans drifted and `qualifier show <path>` to read
annotations for a file.

For writes, use a nonpersonal issuer URI and disable session detection.

```sh
env -u QUALIFIER_SESSION -u CLAUDECODE qualifier record concern path/to/file.rs:42 \
  "Describe the concern" --issuer urn:qualifier:agent --issuer-type ai
```

Use the same environment and issuer flags for replies and resolutions.
Check the resulting `.qual` diff before committing for personal information,
secrets, and session IDs.
