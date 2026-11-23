# contacts_outbound

## What it is

Part of Contacts: the adapters behind `contacts_core`'s ports. The Postgres
repository, the SQS ingress queue, and the connection gateway notifier that
announces graph changes.

## Start here

- `src/names.rs`: `directory-names` feature, reusing the existing user-name owner's profile-over-address-book query without duplicating SQL.

- `src/repository/page.rs`: indexed paging of both graph directions and self, plus exact lookups through `lookup.sql`. Match peers with `lower(... COLLATE "C")` and the strict `macro|` prefix predicate using the two scoped expression indexes; keep raw viewer equality and raw page cursors unchanged. Membership is bounded per input key before names; preserve the LATERAL limit and both custom/generic 100k-row plan regressions. Deploy migrations `20261105044718` and `20261105044750` before the lookup query.

- `src/repository/people_search.sql` (`GET /contacts/search` for legacy viewers, `PeopleSearchService`, models in `../contacts_core/src/models/people.rs`; `search_people_with` in `../contacts_core/src/service.rs` holds the too-short and limit checks both searches share): one ranked query over the viewer's edges, self, and current team (`team_user`); teammates first, then name/email prefix, then byte-ordered name/email. Matches email and Macro profile names only (address-book labels name results but are not searched). Trimmed queries under 2 chars read nothing; limit default 20, capped at 50; 5 s statement timeout. Cost is ~6 index probes per candidate ("User" + `macro_user_info`): ~94k buffer hits / ~100 ms for 15k contacts. Keep candidate ids in the default collation or the joins lose their indexes.

- `src/repository/lists.rs` (`ContactListRepository`): idempotent `INSERT … ON CONFLICT DO NOTHING RETURNING` writes that report only added rows; inbox rows are skipped once the `email_links` row is gone. `process_change` in `../contacts_core/src/service.rs` notifies only owners whose rows were added, naming those contacts as `changed` (`ContactsInvalidation`, at most 500; a removal is sent unknown). `InboxContacts` also writes the legacy `contacts_connections` edge first, so the old read path stays complete and a retry after a failed write still notifies. `POST /contacts` (referral invite, `ContactsService::invite_contact`, synchronous and not gated) writes the legacy edge and then one directed `invited` row caller → invitee (`lists/record_invite.sql`), notifying only the caller (on every call, so a retry after a failed notification still delivers it). Deletion ordering: interactions skip any id with no `"User"` row (matched by id or, for a legacy id stored with capitals, by `lower(email)`; rows always name the canonical id), and after the insert commits `drop_deleted_accounts` checks the ids again (`lists/missing_profiles.sql`) and drops the lists of any whose profile was deleted meanwhile. `delete_user_lists` fails while the profile still exists (matched the same way); account deletion queues `UserDeleted` just before deleting the profile, so the next receive normally finds it gone. A message refused 5 times moves to `contacts-dlq-<stack>` with no replay; that happens only when the profile was never deleted, and a retried account deletion queues it again. Inbox and invited rows may name people with no account, so they are not guarded; a later sync can list a deleted user's address again as an email contact.

- `src/repository/directory.rs` (`ContactListReader`, models in `../contacts_core/src/models/listed.rs`; keys parse with `ContactList`'s `FromStr`, unknown keys are skipped): reads of the list-aware directory, called through `FlaggedContactReads` (pages, lookups) and `ContactsDirectoryService` (`contact_lists` for every viewer). A directory is the owner's `contact_list_members` and `contact_inbox_members` rows, the current team (`team_user`, ids folded with `lower(... COLLATE "C")`; a legacy mixed-case row for the viewer is found through `"User"` `lower(email)`) and self; the audience is the reverse, through the `(contact_user_id, user_id)` indexes. Pages keyset on the C-collated id with `LIMIT` per branch; lookups and list keys take at most 500 ids, two point reads each. The team roster is read whole on every read (no index orders it). The viewer has no lists of their own. 5 s statement timeout. `directory/test/plans.rs` pins custom and generic plans at 100k rows. `search_listed_people` (`directory/people_search.sql`) ranks by list group (teammates, the viewer included when on a team; `interacted`/`invited`; `gmail`/`outlook`; anyone else), then prefix, then name, and returns each match's lists; like the legacy search it reads the whole directory and probes "User" and `macro_user_info` per candidate (~600k buffer hits / ~650 ms for 75k contacts against 500k accounts, the same as the legacy search on that directory), so it is not in the plan test, whose small "User" table makes the planner hash-join it. `inbox_contacts` is one range read of the owner's `contact_inbox_members` rows (~500 buffers for 50k).

- `src/repository.rs`: Postgres adapter; `src/gateway.rs`
  notifies the connection gateway of graph changes: `contacts_invalidation`
  with `{"changed": [...]}` when the contacts to re-read are known, `{}` otherwise.
  For the legacy `Nodes`/`Connections` messages, each user is told the other
  end of each of their connections (≤500, ordered by id), which the web leader
  tab re-reads at once.

## Boundaries

- Depends on: `contacts_core`.
- Used by: the composition roots and `agent_tools`, through the `contacts`
  facade.

## Recipes

- Add a repository query: `src/repository.rs` → its `test.rs`.

## Checks

- `cargo test -p contacts_outbound --all-features -- --test-threads=2` (`SQLX_OFFLINE` unset; needs a local
  MacroDB — see `.agents/rules/rust/guardrails.md`; `directory-names` covers name precedence/account isolation).
- `cargo test -p contacts_outbound --all-features '::case_lookup::' -- --test-threads=2 --nocapture`: canonical point lookup matches legacy-case IDs exposed by paging, rejects invalid marker/Unicode aliases and other viewers, and seeks the new expression indexes at 100k under custom/generic plans. Directory-name tests also preserve viewer-private labels and normalized identities.
