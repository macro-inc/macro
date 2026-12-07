# ClickUp API v2: what the importer reads

Every request the importer sends, and every field and rule it relies on, with
the page of the official reference it follows. Reference:
https://developer.clickup.com/reference (pages below are under
`/reference/<page>`), guides: https://developer.clickup.com/docs. Checked
against the reference as published on 2026-11-30 (pages dated 2026-07-01).

Requests go to `https://api.clickup.com/api` (the reference's server URL)
through the user's Pipedream ClickUp grant: Pipedream's `clickup` app proxies
to `https://api.clickup.com` and adds the OAuth token. Every request is a
`GET` with `Content-Type: application/json`, as the FAQ asks of every request
(`/docs/faq`, "What Content-Type should I use?").

## Terms

`team` and `team_id` in API v2 mean a Workspace; `project` means a Folder
(`/docs/faq`, "What is a team?", "How are projects and Folders related?").

## Requests

| Read | Request | Reference |
| --- | --- | --- |
| `Workspaces` | `GET /v2/team` | Get Authorized Workspaces, `/reference/getauthorizedteams` |
| `Spaces` | `GET /v2/team/{team_id}/space?archived=false` | Get Spaces, `/reference/getspaces` |
| `Folders` | `GET /v2/space/{space_id}/folder?archived=false` | Get Folders, `/reference/getfolders` |
| `FolderlessLists` | `GET /v2/space/{space_id}/list?archived=false` | Get Folderless Lists, `/reference/getfolderlesslists` |
| `Lists` | `GET /v2/folder/{folder_id}/list?archived=false` | Get Lists, `/reference/getlists` |
| `Tasks` | `GET /v2/list/{list_id}/task?page={n}&archived=false&include_closed=true&subtasks=true&include_markdown_description=true` | Get Tasks, `/reference/gettasks` |
| `Comments` | `GET /v2/task/{task_id}/comment[?start={date}&start_id={id}]` | Get Task Comments, `/reference/gettaskcomments`; Task comments pagination, `/docs/task-comments-pagination` |

### Parameters

- `archived=false` is sent on Spaces, Folders, Folderless Lists, Lists and
  Tasks: the importer imports live work only, and the reference shows `false`
  as an example without declaring a default, so it is not left to one.
- Get Tasks:
  - `page`: "Page to fetch (starts at 0)." Responses are "limited to 100
    tasks per page".
  - `include_closed=true`: closed tasks are excluded by default.
  - `subtasks=true`: subtasks are excluded by default.
  - `include_markdown_description=true`: "To return task descriptions in
    Markdown format".
  - `include_timl` is not sent, so a task appears only under its home List
    ("This endpoint only includes tasks where the specified `list_id` is
    their home List"); a task added to several Lists is imported once.
- Get Task Comments: `start` and `start_id` are sent together or not at all
  ("Must be used in combination").

### Paging

- Tasks: from page 0, one page after another, stopping when a page's
  `last_page` is `true` or the page has no tasks. `last_page` is the Get Tasks
  200 response's boolean. The reference marks neither field required; a page
  without `tasks` that does not say it is the last fails the import. A page
  is identified by its rows' `id`s, read apart from the rest of each row: a
  page whose rows were all read already fails the import (`Decode`) instead
  of looping or truncating the List, and so does a page with rows but no
  readable `id`, whose repetition could not be seen.
- Comments: newest first, "the 25 most recent comments" per request. The next
  page starts at the `date` (`start`) and `id` (`start_id`) of the last
  comment of the page before (`/docs/task-comments-pagination`). They are
  read from that last row alone, whatever the rest of it holds; a last row
  without a usable `id` and Unix-millisecond `date` fails the import. A page
  with fewer than 25 comments is the last. A cursor seen twice fails the
  import. Comments are kept oldest first.

## Fields

- Workspace (`teams[]`, Get Authorized Workspaces): `id` (string), `name`,
  `members[].user`. That `members` array is the only Workspace-wide member
  listing in API v2; the importer reads members from it and sends no other
  member request. Each member is decoded on its own: an unreadable one is a
  warning, not a lost Workspace.
- User (Get Authorized User's `User`, also a task's `assignees[]` and a
  comment's `user`): `id` (integer), `username`, `email`. The Workspace
  example has no `email`, so a member without one is kept without one.
- Space (`spaces[]`): `id`, `name`.
- Folder (`folders[]`): `id`, `name`, `parent_folder` ("ID of the parent
  Folder if this Folder is a subfolder. Only present when the Folder is
  nested"). Get Folders returns subfolders "in the same flat list".
- List (`lists[]`, Get Folderless Lists and Get Lists share the item schema):
  `id`, `name`, `content` (its description).
- Task (`tasks[]` of Get Tasks; Get Task's schema for the nested objects):
  - `id`, `custom_id` (nullable), `name`, `url`.
  - The body: `markdown_description` ("Only returned if
    `include_markdown_description=true`"), else `description`, else the
    plain-text `text_content`, the first that is not blank.
  - `status.status` (name) and `status.type`. Status types are `open`,
    `custom`, `done` and `closed`: Macro maps `open` to Not Started, `custom`
    to In Progress, and `done` and `closed` to Completed. An unknown type
    keeps its label and maps by the status name, as Linear's do.
  - `priority` (nullable object) `.priority`: `urgent`, `high`, `normal`,
    `low` (`/docs/tasks`, "Setting Priority": "Priorities cannot be
    customized").
  - `assignees[]`: users. Get Tasks' schema types the items as strings while
    Get Task's are user objects; both are read. The assignee's email is the
    user object's, else the email of the Workspace member with that user id
    (a bare string id is resolved the same way). A Macro task has one
    assignee: the first with an email.
  - `tags[]`: Get Task's `{name, ...}` objects; Get Tasks' schema types them
    as strings; both are read.
  - `parent` (nullable): "the task ID of the parent task", the immediate
    parent for nested subtasks (`/docs/faq`, "How are subtasks represented in
    the API?").
  - `due_date`, `date_created`, `date_updated`: strings of Unix milliseconds
    (the `*_gt`/`*_lt` filters are "Unix time in milliseconds").
  - Due date day: "tasks that don't have a start or due time will default to
    4 am in the local time zone of the user who added the start or due date"
    (`/docs/general-time`), and timestamps are UTC. The response has no time
    zone and no has-a-time flag (`due_date_time` is a Create/Update Task
    parameter, not in Get Tasks' response). The importer takes the UTC date
    of `due_date` plus 10 hours. For an untimed due date that is the intended
    day for every zone from UTC-09:30 to UTC+14:00; further west (Hawaii,
    UTC-11, UTC-12) it is a day late, and a due date with a time can land a
    day off (18:00 UTC becomes the next day). Approximate, by design: the
    task's body keeps the exact instant, RFC 3339 to the millisecond, beside
    the date ("Due: <date> (approximate; due in the source at
    2024-03-10T18:00:07.123Z)"). A due time too far out to shift onto a
    calendar day leaves the date empty, adds one warning to the import, and
    the body keeps the instant alone ("Due in the source at <instant>"). An
    instant whose year is outside RFC 3339's 0000 to 9999 is written in
    Chrono's ISO 8601 expanded-year form, e.g. `+262142-12-31T23:59:59.999Z`.
  - `points` (nullable number): the estimate.
- Comment (`comments[]`): `id`, `comment_text` (plain text of the `comment`
  segments), `user`, `date` (Unix milliseconds, string).

## Rate limits

`/docs/rate-limits`: limits apply per token; 100 requests a minute on Free
Forever, Unlimited and Business, more on higher plans. Over the limit the API
answers `429` with `X-RateLimit-Limit`, `X-RateLimit-Remaining` and
`X-RateLimit-Reset` ("Time when the rate limit will reset, in Unix timestamp
format", seconds). The importer:

- spaces requests 600 ms apart per account (100 a minute, the lowest plan's
  limit), in one process;
- on a `429` or `5xx`, holds the account and retries the same read, up to four
  retries. The hold is `Retry-After` when the answer has one (the reference
  does not document it for ClickUp; it is honoured if sent), else
  `X-RateLimit-Reset`, else a backoff of 1, 2, 4 and 8 seconds;
- holds the account until `X-RateLimit-Reset` when a successful answer shows
  `X-RateLimit-Remaining: 0`, before the next request is refused;
- after the last retry of a `429`, still holds the account the same way
  (reset, else a 16-second backoff), so the next read waits too;
- caps every hold at 15 minutes: the headers are the provider's and not
  trusted, and ClickUp's windows are a minute.

The fields a task needs to be imported are `id`, `name`, `status` and
`url`; a task without them is skipped with a warning that names no content.
Every other field is optional.

## Errors

`/docs/common_errors`: an unsuccessful request answers a status other than
200 with "a JSON error message and error code". The reference does not name
the fields; the importer reads the code from `ECODE` (with the message in
`err`, the names ClickUp's error answers are widely known to use; unconfirmed
until a real response is captured). Only `ECODE` is read, matched exactly; the message and anything else in the body
are never read or kept, so a code mentioned in the message counts for
nothing:

- Token not found (`OAUTH_019`, `OAUTH_021`, `OAUTH_025`, `OAUTH_077`): the
  user revoked the grant. `ForbiddenReason::AccessRevoked`.
- Team not authorized (`OAUTH_023`, `OAUTH_026`, `OAUTH_027`, `OAUTH_029` to
  `OAUTH_045`): the grant was not authorized for that Workspace.
  `ForbiddenReason::WorkspaceNotAuthorized`.
- Any other `401`/`403`: `ForbiddenReason::Other`.

## Not read

Archived Spaces, Folders, Lists and tasks; threaded comment replies (Get
Threaded Comments); custom fields, checklists, attachments, dependencies,
linked tasks, time tracking and start dates. ClickUp's own URLs for Spaces,
Folders and Lists are not in these responses, so their Macro projects link
nowhere; tasks keep their `url`.
