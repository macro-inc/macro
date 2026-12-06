# attachment

The shared contract that turns a reference to any entity into AI-consumable
content (`AttachmentService`, `Attachable`, XML formatting in `src/fmt.rs`), so
AI tools and attachments behave alike in every domain. It depends on no domain
crate: each implements `AttachmentService` in its own `inbound/attachment/`
module, following the local skill
[`WRITE_ATTACHMENT_SERVICE`](.agents/skills/WRITE_ATTACHMENT_SERVICE/SKILL.md).

## Gotchas

- A new attachable type needs its `AttachmentReference` variant in
  `src/models.rs` and, if served behind the router, a route in
  `src/provider.rs` (feature `provider`).
- `AttachmentContent.content` is `NonEmpty<Vec<AttachmentPart>>`: never insert
  a placeholder to satisfy it; return `AttachmentError::NoContent` when
  resolution produces zero parts.
- One failed resolution is a `ResolutionError` entry in the `Attachments`
  batch; it never fails the whole batch.
