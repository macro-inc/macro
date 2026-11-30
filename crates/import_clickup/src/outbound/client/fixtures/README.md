# Fixtures

Every `DOCS_*.json` here is copied from an example in the official ClickUp API
v2 reference (https://developer.clickup.com/reference), not captured from a
real workspace. The page each comes from:

| Fixture | Reference page and example |
| --- | --- |
| `DOCS_get_authorized_workspaces.json` | Get Authorized Workspaces (`getauthorizedteams`), 200 example |
| `DOCS_get_spaces.json` | Get Spaces (`getspaces`), 200 example |
| `DOCS_get_folders.json` | Get Folders (`getfolders`), 200 example (a top-level Folder and a subfolder) |
| `DOCS_get_folderless_lists.json` | Get Folderless Lists (`getfolderlesslists`), the `lists` item example wrapped in `{"lists": [...]}` |
| `DOCS_get_task_in_a_tasks_page.json` | Get Task (`gettask`), 200 example, wrapped in Get Tasks' `{"tasks": [...], "last_page": true}`: the Get Tasks page has no example of its own |
| `DOCS_get_task_comments.json` | Get Task Comments (`gettaskcomments`), 200 example |

The examples are kept as the reference prints them, including its quirks
(the Get Spaces example's member ids are strings with a trailing comma).

The reference's example email addresses are replaced with `example.com` ones
(`user@example.com`, `johndoe@example.com`); nothing else is changed.
