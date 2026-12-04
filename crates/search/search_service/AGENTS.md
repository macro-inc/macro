# search_service

## What it is

Part of the Search feature. OpenSearch-backed search API —
per-entity-type search plus a unified search across them — mounted into
`document_storage_service`, not run standalone.

## Start here

- `inbound/src/api.rs` + `inbound/src/api/search.rs`: the router; one file per entity type
  under `inbound/src/api/search/` (`document.rs`, `email.rs`, `chat.rs`, `channel.rs`,
  `calendar_event.rs`, `call_record.rs`, `crm_company.rs`, `project.rs`,
  `agent_session.rs`), plus `unified.rs` for cross-type search.
- `inbound/src/api/search/simple/`: a second, simpler request/response shape per type
  used by AI tools — kept in sync with the full one by hand.
- Name mode sources: chats (`simple/simple_chat.rs`) and channels
  (`simple/simple_channel.rs`) name-search in Postgres through `name_search`;
  every other type name-searches in OpenSearch. Channels get the query with
  its phrase quotes left out (`as_typed`), as with typed operators: a quoted
  member address matches that whole address, and a quoted phrase matches as
  its words, each whole, in any order. `core/src/unified_page.rs`
  merges them and keeps one cursor slot per source.
- `core/src/unified_search.rs`: the unified search from the caller's turn on
  (which sources run, each index's arguments, the merge), over ports in
  `core/src/{access,names,content}.rs`; `simple_unified.rs` checks the
  request and wires the state's adapters to it.
- `inbound/src/api/context.rs`: `SearchHandlerState`, the shared handler state,
  over the host's `SearchAdapters` (`core/src/adapters.rs`); `document_storage_service`
  composes `PgSearchAdapters` (`outbound/src/adapters.rs`) with its authorization
  service and CRM search service.
- `outbound/src/lib.rs` + `outbound/src/agent_session.rs`: the OpenSearch query
  builders.

## Scope

- Owns: query construction against the `opensearch_types` index and the
  HTTP surface for searching each entity type.
- Not here: indexing/backfill (the writer side) or the service binary that
  hosts this router → `document_storage_service`.

## Boundaries

- Depends on: `opensearch_client`, `opensearch_types`, `macro_db_client`,
  `entity_access`, `properties`, `crm`, `item_filters`, `calendar_events`
  (domain only, no features, for its Macro call rule and label port),
  `rate_limit` (its token bucket, for the API-key search allowance),
  `contacts_core` (for `PeopleNamingService`, which
  `outbound/src/people_names.rs` adapts to the `SearchPeopleNames` port).
- Used by: `document_storage_service` (mounts `search_router`); called
  through `search_service_client`.

## Recipes

- Add search for a new entity type: `inbound/src/api/search/<type>.rs` (handler) →
  `outbound/src/lib.rs` (OpenSearch query) → `inbound/src/api/search.rs` (route) →
  `inbound/src/bin/openapi.rs` → a matching `inbound/src/api/search/simple/simple_<type>.rs` if
  AI tools need it.
- Change the unified search ranking/shape: `core/src/unified_search.rs` and
  `core/src/unified_page.rs`, then the response mapping in
  `inbound/src/api/search/unified.rs` and `simple/simple_unified.rs` together.

## Checks

- Run `cargo test -p search_service_core -p search_service_inbound -p search_service_outbound`
  with `SQLX_OFFLINE` unset and the test database configured.
- The delegated-inbox integration test lives in
  `services/document_storage_service/src/api/delegated_search_test.rs`.
  Run it with `--ignored` and `SEARCH_TEST_OPENSEARCH_URL` set to an OpenSearch
  instance containing the search indices. It removes its indexed test mail.
- `SQLX_OFFLINE=true cargo check` (`just check` recipe in `justfile`).

## Gotchas

- Search spans and logs never carry what the user typed: not the query, its
  terms, or the name term. Skip those arguments and record sizes and enums
  (`term_len`, `search.terms`, `search.search_on`). The unified
  search span is built by `simple_unified::unified_search_span`, which a test
  reads back; add a field there, not by instrumenting the request.
- A unified search (`/search`, `/search/simple`, on both DSS mounts) waits
  for its caller's turn in `domain::search_lanes` after the request's own
  checks (query, paging, cursor, terms, sessions, email filters; ids a source
  parses when it runs, such as channel and CRM company ids, are checked in the
  turn) and before it reads anything: per process, three searches in
  flight for the person's app session (the mention menu sends three one-type
  searches per term) and two for every other caller, the rest waiting in
  arrival order, and one still waiting after
  20 s answered 429 (`SearchError::Busy`, `Retry-After`). OpenSearch has few
  search threads per node, and one caller's burst of heavy searches filled
  them for everyone. The caller (`api::search::caller::search_caller`) is the
  user plus who acts: a signed agent (one lane across all its sessions for
  that user) or routine, else the credential's kind: the app session, a
  service searching for them (`Internal`: the AI tools, an agent's native
  search tools, routine drafting), or an API credential. So a person's app
  searches never wait behind a program's or a service's. The turn covers the
  CRM membership read (so a receipt is never older than its search) and the
  Postgres and OpenSearch search, not enrichment; the span records
  `search.lane`, `search.lane_wait_ms` and `search.lane_outcome`
  (`immediate`, `queued`, `refused`). Lanes are per process, so a caller's
  bound grows with the replica count; DSS builds one `SearchLanes` for both
  mounts. The internal mount runs under `connection_drop_prevention_handler`,
  so a service search whose caller gave up keeps its place in the service's
  lane and runs to the end.
- Before its turn, a unified search sent with a user API key
  (`CredentialOrigin::UserApiKey`, `search.caller = user_api_key`) draws on
  its account's search allowance (`domain::search_allowance`): one token
  bucket per account in Redis, shared by all its keys and every process, of
  200 searches that refills one a second. An empty bucket answers 429
  (`SearchError::RateLimited`, `Retry-After` in whole seconds) without
  waiting in the lane. The lanes bound searches in flight per process; the
  bucket bounds the rate across processes, which lanes cannot. It is a safety
  net, sized from production traces so today's busiest keys, which search in
  batches that a fixed 60-a-minute window would refuse, never reach it;
  measure before tightening it. A bucket that errors or does not answer
  within 500 ms lets the search run. A limited search is not logged as an
  error. The span records `search.rate_limit` (`allowed`, `limited`,
  `unavailable`), `search.rate_limit_remaining` (searches the account may
  still send at once) and `search.rate_limit_wait_ms`. App sessions,
  agents, routines, services, Macro API tokens and account-manager
  credentials never draw on it, and neither does `/search/channel`, which
  takes no lane turn either.
- Search never returns an item in the Trash. The documents and chats indexes
  keep trashed items until a purge (projects leave the index on trash).
  Enrichment drops a document, chat or project hit whose row has `deletedAt`,
  as it drops a hit whose row is gone, so the SDK, the API, the AI tools and
  the web app get the same results. It drops an email thread whose latest
  message is in the trash (`get_thread_summary_info`): a Gmail TRASH label,
  an Outlook Deleted Items folder, or an Outlook trash Macro accepted and the
  provider has not confirmed (`email_pending_mailbox_state`), so a thread
  trashed in Macro leaves results before the indexer removes it. The web
  mapper still checks `metadata.deleted_at`: saved AI chats render their
  stored search results through it, and older ones hold trashed hits.
  `/search/simple` returns hits unenriched and is not covered.
- A phrase is quoted with straight or curly double quotes
  (`terms::is_phrase_quote`), since phones and Macs type `“ ”` and `„ “` for
  `"`. The web app reads a query's quotes too, to gate empty searches and pick
  exact matching (`straightenQuotes`): change both together.
- A query is valid from one character (`terms::trimmed_query` rejects only a
  blank or quotes-only one). Short queries stay bounded in the query builders, not here: a
  term under three characters matches as a whole word in document, chat, call
  and email content, and name, channel, project and calendar prefixes stop at
  256 expansions. Measure a common one-letter word before loosening either.
- Every whitespace-split term is ANDed, so a term the standard tokenizer
  analyzes to nothing (`-`, `@`) matches no document and empties the search.
  `terms::drop_wordless_terms` removes such terms for exact and partial
  queries; run new term handling through it.
- The one exception to the AND is document content under
  `term_matching: dynamic` on the unified request (see `opensearch_client`'s
  `DocumentTermMatching`). It applies only when the request asks for it and
  the `enable-dynamic-search-term-matching` flag is on for the caller
  (`TermMatchingRollout`; local stacks have it on). The adapter never
  makes a search wait on the flag provider: a search gets the caller's
  remembered answer, or off when there is none, and an answer that is missing
  or older than five minutes is re-read in the background, once per caller,
  failed reads remembered as off. So in each process a caller's first search
  after the flag turns on still runs strict. The mode a first page ran is
  carried in the unified cursor (`document_term_matching`) and every later
  page runs it without reading the flag, because processes learn the flag
  independently and a page must not switch mode; a cursor without it decides
  per page. So the flag switches first pages: a search already under way,
  or a hand-made cursor on a request that asks for dynamic matching, keeps
  the cursor's mode. It is a rollout switch, not an access check. The SDK and AI tools
  never send it, so their documented AND holds. Names, emails, channels,
  chats and call records are always a strict AND.
- Calendar events have two scopes (`calendar_event_scope` on the unified
  request): `own` matches the caller's own and delegated calendars by
  owner and inbox link; `shared_with_you` resolves the events shared with the
  caller's channels in Postgres and searches by id, leaving out meetings the
  caller holds a live copy of, paired by `calendar_meeting_uid`. A snapshot
  counts there, since the `own` scope lists it, though it never counts as
  holding the meeting for the conference link. Enrichment re-checks every hit
  against the event's access rule. A caller who does not hold the meeting gets
  no conference link, and `calendar_events`' `content_without_macro_call` takes
  the Macro call out of the description; a provider's own join text in the body
  stays, as it does in a mention preview. Enrichment is the only gate: an id
  named in the `own` scope reaches a share as well. The index stores titles,
  never the description or location, so hits and highlights cannot carry the
  link.
- Agents answer calendar questions from search as often as from
  `occurrences()`, and the `own` scope matches by inbox link, so an event on a
  colleague's calendar comes back under the user's own address. Enrichment
  therefore labels each row with what an occurrence says (`calendarName`,
  `contributesToAvailability`, `inbox`, `role`) through `calendar_events`'
  `CalendarEventLabelReader`: one read per search, never per row, and a failed
  read leaves the labels off rather than failing the search, and missing labels
  mean unknown, never "not theirs". `organizer` stays the provider's raw value,
  which web rows show even where a read-only calendar names the user's own
  mailbox: `NameSearch`'s description is what tells a model that only `role`
  says they organize it. Fields alone did not stop models calling a colleague's
  event "your appointment"; `agent_tools` adds `calendar_events`'
  `off_schedule_summary` to such a result, and that sentence did. Measure a
  change to any of these with the default model on rows that are really in the
  index, and a user whose memory does not describe the behavior under test.

- Typed Mail search operators are read out of the query by the service, so
  Mail's search field, the API, the SDK and the AI tools search the same way
  (`inbound/src/api/search/email_operators.rs`, after `split_operator_terms`): `subject:`,
  `from:` (`from:me` is `EmailQuery::from_me`: mail from any address of the
  caller's own inboxes, resolved in `core/src/access.rs` (`mail_senders`) and
  matched as whole addresses through `EmailSenderCondition`, never the word
  "me"), `to:` (To, Cc and Bcc), `cc:`, `bcc:`, `in:<view>` (the last one
  wins; `in:focus` is the web app's and stays a word here; `in:trash` and
  `in:spam` name folders the indexer keeps out of the index, so they match
  nothing and leaving them out changes nothing), `in:<name>` and
  `label:` (a tag or inbox label of that name, matched with its phrase quotes
  left out through `as_typed`, so `label:"Q3 Plan"` finds a tag named
  Q3 "Plan"), `is:unread|read|starred|shared`,
  `has:attachment` (or `has:attachments`), `after:`/`before:` (a day, from its midnight in the
  request's `time_zone`) and `newer_than:`/`older_than:` (`3d`, `2w`, `1m`,
  `1y` back on that zone's calendar), each with a minus to leave matches out.
  Each becomes an `EmailFilters` field ANDed with the request's own, applied
  before paging; an unknown name or invalid value stays a word. A search that
  types a named operator becomes an email search (no other kind can meet
  them); one that leaves email out, or uses `regexp`/`query` matching, reads
  none. A minus before a plain word or phrase says nothing about email, so
  beside a named operator or in a search of email alone it becomes mail's
  excluded text (`EmailTextPart::Any`), and otherwise the generic reading
  below takes it; a term starting `--` stays a word. Opposite
  operators search nothing. A cursor keeps the first page's moment
  (`query_time_millis`) so relative dates bound the same instants on every
  page, and the response's `query_filters` reports what the operators became.
  `-in:signal` and `-in:noise` stay a word left out: each view is two
  conditions, so leaving it out is an OR across the index and Postgres.
  `inbound/src/api/search/email_operators/typed_operators.json` lists typed terms and whether each
  is an operator; these tests and Mail's search field
  (`apps/web/src/features/email-view/search/email-search-operators.ts`, which
  draws and completes operators) both check it, so change it with the parser.
- Typed search operators that choose kinds and narrow them are read out of
  the query before the email operators, for every caller of the unified
  search (`inbound/src/api/search/search_operators.rs`): `type:doc|task|email|channel|
  call|folder|agent|calendar` (plurals, the Search view's names and
  `event(s)`/`meeting(s)` for calendar too,
  `Kinds::named`) names the kinds (`doc` leaves tasks out through
  `excluded_sub_types`), and Drive's file types (`FileKind`: `pdf`, `md`,
  `docx`, `canvas`, `spreadsheet`, `code`, `image`, `video`, `snippet`,
  `skill`, `other`) narrow documents to them (`apply_file_kinds`: file types
  through `resolve_file_types` filtered to what search indexes, snippets and
  skills by sub type, Markdown leaving those out); a file type beside a kind
  named by sub type is refused (`TypesDontCombine`); `status:` (task
  statuses by id or by the shown name with a space or a hyphen, `done`,
  `todo`, `open`, or `missed`, `attended`, `unattended` for calls; a status
  the app shows in two words reads across them, `status:in progress`), `priority:`, `assignee:` and `author:` narrow to
  tasks (`author:` beside `type:doc` to documents, beside a calendar type to
  events by organizer, and with no type beside an operator that applies to
  no task, such as `from:`, to the kinds it applies to,
  `narrows_by_default`); `tag:` to the tagged
  kinds; `inbox:<address>` to email; `in:#<channel>` (the whole name the
  caller sees, DMs left out, reading up to `MAX_CANDIDATE_PAGES` pages of
  candidates since an unnamed group matches by one member's name) to
  channels and calls. Where the request reaches channels, calls or calendar
  events and the other operators leave them, `from:` reads; `in:` reads only
  where they leave channels or calls. With no email left for Mail's
  operators, both read even where the others or a `type:` leave none of
  their kinds (`reads_beside_other_kinds`), and the search matches nothing
  (`from:me assignee:me`, `type:task from:me`). There, `in:<name>` without a `#` (not one of Mail's
  views or `focus`, `names_mail_view`) names the same channels and Mail's
  label of that name (`EmailLabelMatch`), and `from:` with `me`, an address
  or a name names who sent it: channel senders, call speakers, and mail
  from that address or a sender of that name (`EmailTextPart::From`, as
  Mail's `from:ana` matches, so external senders still match; or
  `from_me`), and the organizer of a calendar event, as `author:` beside a
  calendar type names it: `CalendarEventFilters::organizers`, by address
  (`opensearch_client` indexes and matches `organizer_email` lowercased),
  `me` being every address of the caller's own inboxes, plus the events the
  caller made (`creator_email` one of those addresses) on a Google group
  calendar (`…@group.calendar.google.com`) those inboxes can write, since
  Google names that calendar as the organizer of every event made on it
  (`OrganizerCalendars`, applied only while every organizer group names
  `me`, `own_organizer_calendars`). A colleague's address is never the
  caller's, even on a calendar they share with edit rights, and an access
  role cannot tell a team calendar from the caller's own: Google makes
  everyone who can edit one its owner. `NamedIds::own_organizers` is read
  through `CalendarEventLabelReader::own_organizers` in the lane turn only
  for an organizer `me` on events still searched; delegated inboxes don't
  count. A person is their Macro address. A typed address stays that
  address alone. Each kind keeps its own filter;
  mail meets one sender or one label, so a group of two joined by `OR`
  leaves email out (`Group::reaches_email`), except a `-from:`, which
  leaves out each of its senders, and a `from:` of `me` and addresses
  (`Group::joins_mail_senders`): mail meets it from any of them.
  Each such `from:` is one `TypedConditions::mail_from` group, and
  `simple::filter::mail_senders` turns them into one sender condition once
  the caller's own inboxes stand in for `me`, every group holding. Beside
  `type:email` it is read here too, unless the request reaches only email
  (Mail's own field), and so is a `-from:` joined by `OR`
  (`Group::leaves_out_senders`). Elsewhere (Mail's own field, a single `from:` or
  `in:` beside `type:email`, `-in:`) both stay Mail's, which
  the email operators read. A sender makes channel and call names stop
  matching (a name says nothing of who posted or spoke). Alone, with no
  word, an `in:` name searches the mail it reaches and channels and calls
  drop out (`read_query`), as Mail's operators alone do; a sender
  (`SearchOperators::names_sender`) also keeps channels and calls, and an
  organizer (`names_organizer`) calendar events, which list
  what they sent, said or organized with a filter-only query: the channel
  builder's `lists_senders_alone`, the calendar builder's
  `lists_organizers_alone` and the call builder's speaker-only `has_child`
  (their segments as inner hits, at most `INNER_HITS_PER_RESULT`), within
  the caller's own channels and calls (`ids_only`) and calendars, newest first, their text
  from the start of the message or segment (`no_match_size`). People
  are `me`, an address, or a name (`Person::Named`: a letter or digit and
  no `@`), which names any of the people in the caller's directory it names
  by the contacts "named by" rule, up to `MAX_PEOPLE_NAMED` (20) per name:
  `SearchPeopleNames`, which document-storage-service composes over the same
  per-viewer reads as `contactsNamedBy` (`ContactsPeopleNames`), and the web
  asks the same rule. A people group holding a name applies in
  `apply_names`, assignees as a property filter it returns. `OR` (in any case) between two of the same
  operator joins their values, and every other `OR` is dropped from the
  terms unless no other word is left to find (`OR -draft`): `tea OR coffee`
  searches both words, so no row marks "or". A term typed in quotes from
  its start (`"OR"`, `"from:me"`, `"-draft"`, `TypedTerm::is_quoted`) is
  text to find: `split_operator_terms` keeps its quotes through both
  operator readers and the minus, and `limited_terms` searches it without
  them (`as_searched`). Chat and company names match
  their words as one phrase, so `name_search_term` puts back an `OR` between
  two words; channel names match word by word and drop it, from the terms as
  typed so a quoted one stays (`channel_name_search_term`), in `/search` and
  in the agents' `/search/channel/name`. Repeated without it, each must hold, and kinds that
  cannot meet them all are left out, except `type:`, `status:` and
  `priority:` (`takes_one_value`), which an item has one of: their repeated
  values join the group of their name as alternatives. Mail's operators never
  join: repeated with or without `OR`, each must hold. A value with a
  space is quoted; the Search field quotes a known multi-word tag or
  channel name for the caller. Status and priority need no lookup, nor
  people by `me` or address; tag, inbox, channel and people's names
  resolve for the caller inside their lane turn (`core/src/operator_names.rs`)
  through the queries tag, inbox and channel name search already run and
  the directory's named-people read, and a name reaching nothing matches
  nothing (mail keeps its own match of a sender's name).
  Tags are groups that must each hold, any one option id of a group being
  enough (`TagFilter`): each `tag:` (with the values `OR` joins, and every
  tag set a name is in) is a group, beside the request's own
  `tag_option_ids`, which are one group, or one per id under
  `tag_filter_mode: all`. Every tag source applies them as groups: the
  OpenSearch builders through `build_tag_filter` (one nested clause per
  group) and the Postgres chat name search, one `?|` probe per group.
  Refused with a 400, and not logged as errors: two `from:` beside a
  `type:` that names calls (`SpeakersDontCombine`; untyped, calls drop out), operators or minus words leaving no word unless
  only email is searched (`OperatorsNeedAWord`), more than
  `MAX_CHANNEL_NAMES` channel names, more than `MAX_PERSON_NAMES` (5)
  distinct people's names (`TooManyPersonNames`: each reads the caller's
  whole directory, about 0.3 s on the largest dev directory, and they run
  side by side). An unknown name or invalid value stays
  a word. A `tag:` or `in:#` value needs a letter, a digit or another
  non-ASCII character such as an emoji (`tag:🔥`); ASCII punctuation alone
  (`tag:-`) stays a word. `terms::names_something` is that rule, and Mail's
  reader applies it to every value, so `label:🔥` and `in:🔥` name a tag or
  label, while its text operators (`subject:`, `from:` and the rest) still
  need a letter or digit, since text is matched by its words. Tag and
  channel names match with their phrase
  quotes left out (`core/src/operator_names.rs` `as_typed`, and
  `outbound/src/operator_names.rs` for channels), since a typed term drops them. `inbound/src/api/search/search_operators/typed_operators.json` lists typed queries
  and how many operators each holds; change it with the parser.
- A minus before `from:`, `author:` or `assignee:` (`-from:me`, `Group::exclude`)
  reads where the operator without it reads, narrows the kinds as it does,
  and leaves out what it names on each kind (`LeftOut`, carried beside the
  soup-shaped filters, which have no exclusions): channel senders and call
  speakers (`excluded_sender_ids`, `excluded_speaker_ids`, a segment by
  them never matching, so a call still matches by what others said),
  document and task owners (`excluded_owner_ids`), task assignees
  (`excluded_property_filters`), event organizers by address, and for `me`
  every own inbox address plus what the caller made on their group
  calendars (`excluded_organizer_emails` and `excluded_organizer_calendars`,
  `leave_out_names`), and mail as Mail's `-from:` does (`from_me` false, or
  an excluded `EmailTextPart::From`). Each operator's people add to one
  list, so `-from:a -from:b` and `-from:a OR -from:b` both leave out a and
  b (beside `type:email`, Mail's operators read the first and this reader
  the second); `OR` joins only operators with the same minus. Beside the
  operator without it both hold (`from:me -from:me` finds nothing, and
  searches no mail), and only included `from:` count toward
  `SpeakersDontCombine`.
  Alone it lists everyone else's as a sender alone lists theirs; a name
  naming nobody leaves out nothing, and with no word the kinds it alone
  let the search list drop out (`LeftOut::leave_out_unlisted`), as `from:`
  of that name does. A minus before any other operator stays a word a
  minus leaves out.
- A minus before a word or quoted phrase (`-draft`, `-"team lunch"`) leaves
  out what holds it in every kind the unified search reaches, for every
  caller (`terms::left_out` is the one rule; Mail's reader uses it too).
  After both operator readers, `limited_terms` takes the minus words the Mail
  reader left (`terms::take_left_out_terms`, exact and partial matching
  only) as `ReadQuery::excluded_terms`, counted toward `MAX_SEARCH_TERMS` and
  cut to `MAX_TERM_CHARS`. They reach every OpenSearch index as
  `UnifiedSearchArgs::excluded_terms` (each leaves out what the word would
  match as one of its terms in the search's mode; email as Mail's excluded
  text), and the Postgres name searches as excluded patterns built like
  their own: chat names (`name_search`), channel names as the viewer sees
  them, and CRM company names and domains. The name search text drops them.
  `/search/channel` and the per-type endpoints read no minus, as they read
  no operators. The web Search field waits for a word while every word is a
  minus word, and leaves local name matches that hold one out
  (`apps/web/src/features/next-soup/core/search-operators.ts`).
- `simple_unified.rs` merges its sources (chat and channel names, content,
  CRM) into one page with `merge_unified_page`: a stable sort by time alone,
  so results of one time keep the order their own search gave them (content by
  entity id then message id ascending, the name searches by id descending),
  cut at the first hit of the first entity past the page size. Each source
  resumes after the last of its hits on the page, or where its own search left
  off when the page kept them all (counted in hits). Keep both: a tiebreak of
  the merge's own reorders a source's ties, so its cursor resumes after the
  wrong one and a result repeats or is skipped; and keeping a later hit of an
  entity already on the page (a channel's next message) past a cut result
  moves its source's cursor past that result for good.
  `simple_unified/test/paging.rs` pages through simulated sources that sort as
  their searches do.
- Find in a channel reads `from:` in the web app and sends its people as
  `/search/channel`'s `sender_ids`. With `sender_ids` the endpoint needs no
  query (`channel_search_terms`), and its builder opts in with
  `ChannelMessageQueryBuilder::lists_senders_alone` to a filter-only query
  over the requested channel ids (`ids_only`). Unified search opts in too,
  over the caller's channels, so a sender alone lists their messages there.
- The typed conditions that are not thread states run in OpenSearch: text
  matches, labels and tags (`labels` terms or the nested tag filter, each name
  resolved for the caller in Postgres; a required name naming nothing matches
  nothing), favorites (the caller's favorite threads as required or excluded
  ids) and the sent range on `sent_at_millis`, which is stored for sorting
  only (doc values, not indexed), so the range is checked per candidate.
  `has:attachment` and the left-out views past `MAX_THREAD_SET_ALLOWLIST`
  are page checks: `ThreadStates::excluded` runs each as its own positive
  check and drops the threads it matches.
  A label matches a message only in an inbox the caller owns or manages
  (`UnifiedEmailSearchArgs::label_link_ids`, filled from the inboxes search
  reaches), for `label:`, `in:<name>`, `include_labels` and `exclude_labels`
  alike, and a hit from any other inbox (a thread shared with the caller)
  comes back with no labels: the labels people make are theirs.
- Email search reaches mail by the inbox holding it (`link_id`), in the
  inboxes the caller can reach (`fetch_search_inboxes_for_macro_id`: the set
  `fetch_inboxes_for_macro_id` returns, their own and those delegated to
  them), plus the threads it names by id (shares, folders, view allowlists).
  Never scope it by owner: the index files every inbox of one person under
  that person's `user_id`, and inboxes are delegated one at a time, so the
  owner's id reaches inboxes the caller was never given. These are
  `UnifiedEmailSearchArgs::inbox_link_ids`, empty when a search reaches
  threads by id alone (folders, view allowlists, shares only), unlike
  `label_link_ids`, which keeps the caller's own labels matching there. An inbox whose
  disconnect has started (`deleting_at`) is excluded by `link_id` at once,
  because search-processing deletes its documents only after the email
  service purges its rows. Threads someone else shared from such an inbox
  are not excluded.
- Email filters mean what the Email list query means by them, applied before
  pagination (`core/src/email_search.rs`). Shared threads are resolved from
  `entity_access` grants to the caller's sources, leaving out their own
  inboxes, and searched by id (at most `MAX_SHARED_THREADS`); `email_thread_ids`
  narrow by id. Calendar only and `view` (Sent, Drafts) are `ThreadSet`
  allowlists read from the partial index each view reads
  (`idx_email_threads_calendar_view`, `idx_email_threads_sent_view_link_ts_id`,
  `idx_email_messages_drafts_view`), at most `MAX_THREAD_SET_ALLOWLIST` per set,
  past which the set is checked per hit; two sets intersect. Read, done
  (`inbox_visible`), notification state and attachment kinds can each cover
  most of a mailbox or have no index, so `read_until_page_kept` checks each
  page's email threads in Postgres and reads further pages until the page is
  full, the results end, or `MAX_EMAIL_STATE_ROUNDS`; the span records the
  rounds and whether the bound was reached. Attachment kinds are read from
  `email_attachments`, as the list's built-in tabs filter them, not from the
  thread flags, which saved views read and which are not backfilled
  everywhere. `email_filters.view` is search only: expanding it into a list
  filter is an `ExpandErr`. `project_ids` (Drive folders) is an allowlist with
  the list's Project candidate rule (`entity_access::project_email_threads`):
  the caller's own threads in the folders, every thread in a folder granted to
  their sources whoever's inbox holds it, and thread shares in the folders,
  at most `MAX_PROJECT_THREADS`, from at most `MAX_EMAIL_PROJECTS` folders
  (more is a 400); the other thread-level filters are then checked per hit.
  Each folder's read stops once it has the cap's worth of threads the caller
  reads, so a granted folder is not read whole; a folder without a grant is
  read until then or to its end under the query's 5 s statement timeout.
  Thread shares are probed only for
  threads in folders the caller holds no grant on. `crm_domains` and `crm_addresses` are rejected with a 400
  (`UnsupportedEmailFilter`): they need the list's CRM team scope and consent. The core's
  `reject_unsupported_email_filters` decides both refusals (`EmailFilterRejection`); inbound maps them
  to `SearchError` with the same messages and status.
  Enrichment reads a shared hit through its owner's inbox after `shared_among`
  confirms a grant on the thread or on its folder; a revoked grant drops it.

## Related

- Rules: `.agents/rules/rust/architecture.md`

- CRM search authorization uses the host's primary pool so member revocation cannot be reversed by replica lag; denied viewers receive no CRM matches or enrichment.
