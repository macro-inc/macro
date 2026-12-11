# channels

Chat's channels, threads, reactions, attachments and DMs, and the shared
message store other domains comment on. Labels → `crates/comms/channel_labels`;
receipts → `crates/comms/messages`; built-in agent triggers → `crates/comms/channel_bots`.
Many crates call this one: check callers before changing a public service
method. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p channels_core -p channels_inbound -p channels_outbound --all-features` (`SQLX_OFFLINE` unset); repository
  tests are feature-gated and skipped without it.

## Gotchas

- Batch channel previews take at most 100 IDs (400 above), parse canonical
  UUIDs and query at most 500 IDs per statement under a timeout; keep the UUID
  column uncast and membership EXISTS fenced so generic plans probe only the
  requested channel and user keys. `has_access` follows the channel list and
  entity access's `get_channel_role` (a team channel's team members get
  ViewOnly), not `GET /channels/{id}`; a row without it returns `no_access`
  with no name (a DM's name lists its members).
- Every message write goes through this crate's domain service; don't add a
  parallel message path elsewhere.
- Channel deletion is authorized only in `ChannelServiceImpl::delete_channel`,
  which REST and permanent entity deletion both call.
- `outbound/src/channel_name/match_channel_names.sql`, `historical::find_dm` and
  the by-id channel list look rows up by key behind `OFFSET 0` fences, under
  statement timeouts. Keep that shape: generic plans for viewers in thousands
  of channels took seconds or read whole tables.
- A list page's cursor comes from each channel's own activity row; a channel
  without one moves the cursor and the next page skips channels.
- Notification filters read `user_notification`'s copied entity columns, never a
  join to `notification`, which walks every user's history on the channel.
- A bot message posted for a person shares, as that person, only items that bot
  created for them in the thread (`PgAgentCreations`); anything else fails safe
  as unshared.
- Comment attachment references are authorized through the
  `CommentParentAccess` port; a service built without
  `with_comment_parent_access` withholds them.
- `EditChannelMessage` / `DeleteChannelMessage` act as the bot only on a message
  that bot posted for the caller (`Message::posted_by_bot_for`).
- In an agent DM, a mention notifies only the DM's members.
- An email thread an agent (bot or teammate) links in a message never grants
  the channel access (`shared_by_posting`); a person's post still does.
- DM invitation emails stay distinct from channel invites; don't merge templates.

## Related

- `crates/comms/messages/AGENTS.md` (receipts)
