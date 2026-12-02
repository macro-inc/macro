# Teammate emergency broadcasts

A file added here is an emergency broadcast to the hosted agent teammates.
**Merging it to `main` sends it**: the `Teammate broadcast` workflow
(`.github/workflows/teammate-broadcast.yml`) posts it to dev, then, once dev
took it, to prod. Each teammate it matches must read it now: a `notice` is text
to act on, a `stop` ends running work and takes no new work until a `resume`
matching the teammate lifts it.

## Format

One Markdown file per broadcast, named `<NNNN>-<slug>.md`: four digits, a dash,
then lowercase letters, digits and dashes (at most 80 characters without
`.md`). Take the next free number.

```markdown
---
id: 0007-pause-deploys
kind: notice
targets:
  environment: prod
  teams: [3f2b8a4e-1c2d-4e5f-8a9b-0c1d2e3f4a5b]
  channels: [stable]
  versions: [3.1.0, 3.1.1]
---

Stop deploying to production until further notice.
```

- `id` (required) is the file name without `.md`.
- `kind` (required) is `notice`, `stop` or `resume`.
- `targets` (optional) narrows who gets it; leave a filter out to match every
  value, and filters combine with AND:
  - `environment`: `dev` or `prod` to send to that one only; both otherwise.
  - `teams`: team ids (uuids).
  - `channels`: release channel names.
  - `versions`: teammate runtime versions (semver).
- The text after the closing `---` is what teammates read, trimmed: required
  for a notice, optional context for a stop or resume, at most 4000 characters.

The frontmatter is a small YAML subset: `key: value` lines, the one nested
`targets` map, lists as `[a, b]` or indented `- a` lines, and plain, `"double"`
or `'single'` quoted strings. Pull request CI (`Teammate broadcasts`) checks
every new file against these rules.

## Files are append-only

Never edit, rename or delete a file once it is merged: the run fails, and the
id is already spent (sending different content under a sent id is refused).
To change course, add a new file, for example a `resume` after a `stop`, or a
corrected `notice`. This README is the only file here you may edit.

## Break-glass

If a send failed (an environment was down, a run was cancelled), run the
`Teammate broadcast` workflow by hand from `main` with the broadcast's `id` and
one `environment`. It sends that file as it is on `main`; a broadcast already
sent with the same content is answered as sent, so a retry is always safe.
