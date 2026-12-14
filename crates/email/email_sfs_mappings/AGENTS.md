# email_sfs_mappings

Where an image the email service rehosted to the static file service lives,
keyed by its source URL or key (`email_sfs_mappings`), so each source is
uploaded once. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- A mapping keyed by a URL serves every inbox that sees that URL, so only
  public URLs are stored by URL (`sfs_map` drops private ones); a per-inbox
  source carries the inbox in its key, as Outlook avatars do.

## Checks

- `just rust-test -p email_sfs_mappings_outbound`
