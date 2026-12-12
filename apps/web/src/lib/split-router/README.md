# SplitRouter

## Leave guards

`useBeforeLeave` runs when a navigation leaves the registering route, closes its
pane, or changes an explicitly watched search namespace. Returning `false` keeps
the current destination. Opt into `descendants: true` when opening or replacing a
child route also leaves an unsaved draft, and into `params: true` when a change to
the route's params (a path segment such as a settings tab) keeps the view mounted
but replaces what it shows. Solid cleanup only unregisters the
guard. Routes that share a `mountKey` count as one route: moving between them
keeps the view mounted and does not leave it.

Use `context.onCommit(callback)` to stage a synchronous side effect that must run
only after the navigation commits. Capture outgoing state while the guard runs;
the callback runs after the new panes and URL are applied, when the outgoing
component can already be disposed.

Callbacks belong to the navigation, not the guard phase or the mounted component.
Refusal, cancellation, supersession, disposal, and failed application discard all
staged callbacks. Unchanged navigation and activation of another content owner do
not publish callbacks. Late registration after the guard phase ends is ignored.
A throwing callback is logged without changing the successful navigation result
or preventing later callbacks from running.

Preload and middleware errors that the router recovers from still allow commit
callbacks when navigation commits. Host-leave permission checks cannot confirm
that the host actually navigates, so their `onCommit` registration is a no-op.

## Layout tree

`panes.layout()` is how the open panes tile: a tree of `row` (side by side)
and `column` (stacked) splits with each child's share. Its panes in
depth-first order are `panes()`, so positional `sN.*` search keys and history
state are unchanged. A new pane either splits an open pane (placement
`{ split, side }`) or becomes a column at `insertAt`. Removing a pane collapses
its split; moving panes keeps the tiles and refills them in the new order.

The URL records the tree only when some panes are stacked, in the `layout`
search key: `p` is a pane and `r<n>`/`c<n>` a split of the next `n` shapes, so a
pane beside two stacked panes is `/a/~/b/~/c?layout=r2pc2pp`. Without the key,
or when it doesn't fit the URL's panes, the panes sit in one row. Sizes stay
out of the URL; `resizeLayout` changes them, `layoutSnapshot` captures them,
and `restoreLayout` brings them back.

## Parked layouts

`layoutSnapshot` and `restoreLayout` capture and bring back whole layouts.
To keep a layout's views mounted while another shows, park it instead:
`openLayout` shows a captured layout (or `layoutFromHref`) in new panes, and
`showLayout` shows retained panes again; both park the open panes, which leave
the URL but keep their histories in `retainedPanes`. Nothing leaves, so no
leave guard runs, unless `closeOpen` removes the open panes. `discardPanes`
forgets parked panes. URL navigation never reuses a parked pane id. Parked
panes keep their tiles: `layoutOf` says how a pane tiles, open or parked;
`showLayout` brings a group back in its tiles; and snapshots of parked panes
and `layoutFromHref` carry them.

## Removed entries

`removeEntries` drops a pane's entries that show something gone, such as a
deleted project. The router then tells its history adapter which entry ids it
dropped (`forget`), and the browser's Back and Forward pass over browser
entries that show one in any pane, going on the same way as the router's own
Back does. Every removal, also one that finds nothing in a pane, gives the
adapter a rule for the rest of the session (`skip`): pass over entries that
show what it matched under an id no pane holds, such as ones the router's own
Back rewrote away from, ones from before a reload, or ones of a closed pane.
The adapters also record the browser locations the tab has shown (`shown`, the
newest 100 browser entries), and a removal forgets the ids among them that no pane holds and
that show what it matched, so those stay passed over after later reloads too.
Back always takes another step, so it can leave the app; when the browser
doesn't move (nothing comes before a tab's first entry), that entry shows where
Back started from instead. Forward returns where it started when no entry is
known beyond. The adapters keep the ids and the shown locations in the tab's
`sessionStorage`, so a reload still passes over them; the rules last until a
reload.

What a removal hid can come back, such as a trashed email thread on Undo or
when the Trash fails. Then the removal is released (`releaseRemoval` with its
predicate; the split layout's `globalRemoveFromSplitHistory` returns the call):
its rule ends and it releases its hold on each forgotten id, including those
from the shown locations. An id becomes reachable when no removal holds it;
ids forgotten before the current document stay forgotten. The panes' histories
stay without those entries. A released predicate stays released,
also for a removal that runs or commits after the release.

The Solid Router adapter passes over only in path mode: under `HashRouter`
(the desktop and mobile apps) it keeps Back and Forward as they were, since
those apps' Back and Forward controls go through the panes' own histories. A
webview's own Back there, such as a mouse back button the webview handles,
still reaches removed entries.

A pane whose entries are all gone can't drop them, since a pane keeps at least
one: close it with `close(pane, { replace: true, forget })`. `replace`
replaces the browser entry that showed the pane instead of adding one, and
`forget` drops the closed pane's entries it matches the way `removeEntries`
does, so Back and Forward pass over earlier browser entries that show them,
after a reload too. A deleted project's split closes this way.

## Outlets

An outlet outside a pane renders the first available pane. While no pane exists,
it renders its supplied fallback without calling pane-scoped hooks. It starts
rendering the pane when one becomes available. An outlet already inside a pane
continues that pane's route branch, even when no explicit `pane` prop is given.

Route preloads resolve the destination leaf's `toReference` once and pass it to
ancestor data preload hooks. Canonical reference params preserve targets in both
scoped router search and external links. Hover preloads use the router lifetime
signal; disposing an account's router cancels deferred query admission.
