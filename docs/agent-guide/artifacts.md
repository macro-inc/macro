# Artifacts

An artifact is an HTML page an agent published as a Macro document (file type
`artifact`). Behind the `enable-artifacts` flag (on in local and dev builds;
`VITE_ENABLE_ARTIFACTS` overrides it). How it works:
[architecture](../architecture/artifacts.md).

## Route

`/app/artifact/<document id>` opens the artifact block. Agents may open it for
the person who prompted them (`macro.ui.open`). With the flag off the block
says artifacts aren't available.

There is no New menu entry: artifacts are created by agents through the SDK
(`macro.artifacts.create`).

## What the block shows

- The standard document header: title menu (Versions, Scene, Rename, Move,
  Delete; no Copy or Download), the permissions badge and Share.
- On desktop, a version picker (when there are several versions) and a scene
  picker (when the current version has scenes). On touch they are rows of the
  title menu.
- An older version shows a banner with Show current, and Restore for editors.
- The page itself is an iframe on `frame.<content host>` (sandbox
  `allow-scripts allow-same-origin`), which holds the page on
  `<document id>.<content host>`. Locally the content host is
  `artifacts.localhost:8086`, served by DSS.

## Driving it

- The page runs in two nested cross-origin frames: read or click inside it with
  the frame target of the browser tool, not the app's DOM.
- The page cannot open popups, submit forms or navigate away; links that try
  do nothing. That is the sandbox working, not a bug.
- The content token in the page URL lasts five minutes and the app renews it
  in place, without reloading the page.
- Share: the link options for an artifact are Off and Team members, and a link
  grants View only. People and channels can get Can view, Can use or Can edit
  ("Can use" is the stored Comment level).
- Shared reads: the share dialog has an Access card (a tab of the drawer on
  phones): "Uses your access", "Its own data", and "Shared by <owner>" with
  each read in plain words, when it was updated or that it is frozen, and how
  many people see it. The owner gets Approve (or Review, for a changed read),
  Refresh now and Revoke; everyone else sees "Waiting for <owner>". Approve
  opens a dialog with a preview of the rows, today's count, Keep up to date or
  Freeze, and how many people can't open the database today. While reads
  wait, the owner sees a bar under the header with Review and a count on
  Share. A database's share dialog lists the artifacts sharing it.
