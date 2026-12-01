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
| `Spaces` | `GET /v2/team/{team_id}/space` | Get Spaces, `/reference/getspaces` |
| `Folders` | `GET /v2/space/{space_id}/folder` | Get Folders, `/reference/getfolders` |
| `FolderlessLists` | `GET /v2/space/{space_id}/list` | Get Folderless Lists, `/reference/getfolderlesslists` |
| `Lists` | `GET /v2/folder/{folder_id}/list` | Get Lists, `/reference/getlists` |
| `Tasks` | `GET /v2/list/{list_id}/task?page={n}&include_closed=true&subtasks=true&include_markdown_description=true` | Get Tasks, `/reference/gettasks` |
| `Comments` | `GET /v2/task/{task_id}/comment[?start={date}&start_id={id}]` | Get Task Comments, `/reference/gettaskcomments`; Task comments pagination, `/docs/task-comments-pagination` |

### Parameters

- `archived` is never sent on Spaces, Folders and Lists, nor on Tasks: the
  reference's default leaves archived ones out, and the importer imports live
  work only.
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
  200 response's boolean. A page whose readable tasks were all read already
  fails the import (`Decode`) instead of looping or truncating the List.
- Comments: newest first, "the 25 most recent comments" per request. The next
  page starts at the `date` (`start`) and `id` (`start_id`) of the last
  comment of the page before (`/docs/task-comments-pagination`). A page with
  fewer than 25 comments is the last. A cursor seen twice fails the import.
  Comments are kept oldest first.

## Fields

- Workspace (`teams[]`, Get Authorized Workspaces): `id` (string), `name`,
  `members[].user`. That `members` array is the only Workspace-wide member
  listing in API v2; the importer reads members from it and sends no other
  member request.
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
  - `markdown_description` ("Only returned if
    `include_markdown_description=true`"), else `description`.
  - `status.status` (name) and `status.type`. Status types are `open`,
    `custom`, `done` and `closed`: Macro maps `open` to Not Started, `custom`
    to In Progress, and `done` and `closed` to Completed.
  - `priority` (nullable object) `.priority`: `urgent`, `high`, `normal`,
    `low` (`/docs/tasks`, "Setting Priority": "Priorities cannot be
    customized").
  - `assignees[]`: users. Get Tasks' schema types the items as strings while
    Get Task's are user objects; both are read, and only a user object can
    carry an email.
  - `tags[]`: Get Task's `{name, ...}` objects; Get Tasks' schema types them
    as strings; both are read.
  - `parent` (nullable): "the task ID of the parent task", the immediate
    parent for nested subtasks (`/docs/faq`, "How are subtasks represented in
    the API?").
  - `due_date`, `date_created`, `date_updated`: strings of Unix milliseconds
    (the `*_gt`/`*_lt` filters are "Unix time in milliseconds").
  - `points` (nullable number): the estimate.
- Comment (`comments[]`): `id`, `comment_text` (plain text of the `comment`
  segments), `user`, `date` (Unix milliseconds, string).

## Rate limits

`/docs/rate-limits`: limits apply per token; 100 requests a minute on Free
Forever, Unlimited and Business, more on higher plans. Over the limit the API
answers `429` with `X-RateLimit-Limit`, `X-RateLimit-Remaining` and
`X-RateLimit-Reset` ("Time when the rate limit will reset, in Unix timestamp
format", seconds). The importer spaces requests 600 ms apart per account (100
a minute), holds the account until `X-RateLimit-Reset` on a `429` (or when an
answer shows `X-RateLimit-Remaining: 0`), and retries a `429` or `5xx` up to
four times with backoff when no reset is given.

## Errors

`/docs/common_errors`: an unsuccessful request answers a status other than
200 with "a JSON error message and error code". The reference does not name
the JSON fields, so the importer looks only for the documented codes in the
body and keeps none of its text:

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
