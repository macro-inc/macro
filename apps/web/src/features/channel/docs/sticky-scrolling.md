# Channel scrolling

`Channel/ThreadList.tsx` uses TanStack Solid Virtual with `anchorTo: 'end'` and
stable message IDs. The virtualizer owns prepend anchoring, following new rows,
and compensation when measured messages grow or shrink. `followOnAppend` is
only enabled when the query includes the newest page. Reading older history
must never be interrupted by incoming messages.

Use the same 1px end tolerance for TanStack, composer/viewport resizing, and saved
positions. Scrolling up beyond rounding tolerance stops following, even a few pixels
from the bottom; returning to the end resumes it.
Acknowledging a send replaces the optimistic message ID, temporarily replacing its
measured height with an estimate. The core patch also allows bottom following when
the last key changes without increasing the row count (`nextCount >= prevCount`),
so acknowledgement keeps the end anchor through remeasurement. Following still
requires an existing bottom pin and `followOnAppend`; readers in history retain
their position. A loose end threshold treats that intermediate
layout as pinned and applies the estimate-to-measurement delta as a backward scroll.
ResizeObserver measurements also run in the current frame: delaying them with
`useAnimationFrameWithResizeObserver` exposes stale row and composer geometry.
This applies to the list's geometry measurements. The composer's compact versus
expanded layout decision runs in the next animation frame when triggered by a
resize, so it cannot resize an already-measured ancestor during observer
delivery. Draft edits still measure in a microtask before paint.

The list exposes three navigation operations: `scrollToLatest`, `scrollToMessage`,
and `scrollToElement`. Message navigation can include keyboard intent for pagination.
`initialPosition` chooses latest, a mounted target, or a saved snapshot; these are mutually exclusive. `onReady` publishes the handle after the
first measured layout and can return a cleanup to release it on unmount.

`createScrollLifecycle` owns initial positioning: waiting for layout → waiting for
an element or ready → disposed. Layout notifications advance it in the measurement
microtask. Element positioning, a newer navigation, or a user scroll cancels the
fallback permanently. There is no effect watching an initial-scroll boolean.
`Channel` keeps one pending latest request while the query loads and the rendered
list catches up. A message navigation or user scroll cancels it; stale request
completions cannot move the viewport. A pagination error still permits navigation
within retained messages. `onScroll` publishes state and a snapshot captured
together before callers can start another navigation, and attempts the pending
latest request against that layout.
The remaining list effects bridge changing insets and row indexes to DOM measurement.

The virtualizer stays disabled while the message index is empty, so it evaluates
the initial bottom offset against the first loaded page instead of caching zero.
Saved sizes also seed that offset, keeping the first rendered range at latest in
channels whose measured rows are much taller than the default estimate.
Mounted rows read their current DOM height synchronously, including when restoring
saved measurements. Initial navigation to latest runs after those measurements in
a microtask before paint. Using cached heights until ResizeObserver fires exposes
the wrong bottom position, even when the scrollbar is already at its end. History
uses `initialOffset`; replaying the saved offset after measuring would discard the
anchor corrections for changed rows.

Rows are positioned inside one sizer that includes the floating header/composer
insets. Short conversations are bottom aligned. Before a scroll correction is
written, `writeScroll` synchronously commits the current total to the sizer;
otherwise a growing last row can clamp the scroll against the old DOM extent.
Viewport and inset changes explicitly scroll to the end only if previously pinned.
A width change (a split opening or closing beside the channel) rewraps every row.
The core only compensates a remeasured row that lies entirely above the viewport,
so the row spanning the top edge would push the message being read down. Rows
remember the width they were measured at; a row measured at another width is
compensated whenever it starts above the viewport, like a first measurement, so
the first message starting in view keeps its position. This covers rows measured
at the old width that remount later as the reader scrolls up, and sizes restored
from a scroll snapshot, whose width is unknown.
The backend-free browser regression narrows and widens the production list and reopens it at another width:
`bunx playwright test --config src/features/channel/Channel/browser-test/playwright.config.ts`.
The offset observer distinguishes instant programmatic scrolls from user scrolling,
including scroll events dispatched while our own `scrollTo` runs, so our own
corrections neither start nor prolong gesture compensation.

Safari wheel scrolling and iOS touch scrolling use a separate logical offset while a gesture is
active. Size and prepend corrections counter-shift the rows instead of writing
`scrollTop`: WebKit drops a write that lands while native scrolling is still moving,
and the list jumps by the whole adjustment. Any native scroll event activates
compensation, because iOS sends no `touchstart` for a fling that begins during momentum.
Scroll observations and saved snapshots include that adjustment. After touch release,
once 150ms pass without input or scrolling and `scrollTop` has not moved in that time,
the adjustment is removed and committed to the DOM offset in the same task. A busy
main thread can delay scroll events beyond 150ms while momentum continues, so the
timer alone is not proof that scrolling stopped.
The sizer's height excludes the adjustment during this period, so its end moves with
the shifted rows: native scrolling stops at the latest message instead of continuing
into blank space below it (or stopping short of it), and the distance to the bottom
compares native positions.
Because a gesture never moves the native top boundary, rows above that are taller than
their 96px estimate would only grow the adjustment, and a long fling stops at
`scrollTop` 0 with history still above it. On WebKit the range extractor
therefore keeps rows up to twelve viewports above the reading position mounted
and measured before a gesture reaches them, adding at most six unmeasured rows
per range pass.
Scroll boundaries follow the same rule: momentum bounces there, and a finger can hold
the list against an edge. Explicit message, reply, latest, and pinned viewport/inset
navigation flush the adjustment before computing targets.
Elastic overscroll must return in bounds before a correction is committed. Touch end
and cancellation listeners stay on the original event target even if its row unmounts.
The `@tanstack/virtual-core` patch adds `useIOSScrollDeferral`, enabled by default.
This list disables it because core deferral updates row positions without applying
the matching scroll correction, which jumps to unrelated messages during a prepend.
Channel compensation keeps logical row positions and offsets synchronized instead.
A remeasured row entirely above the viewport moves the scroll by its change in
either scroll direction, in every browser. The core skips that correction while
scrolling backward, which let an image loading above the viewport push the
messages in view down by its height as the reader scrolled up. While the reader
scrolls up, the row across the top edge is corrected too when its bottom is above
the composer and it is not the last row: its image often loads once it is in view.
At rest or scrolling down, that row keeps its visible part still, so a disclosure
opened in it or a reply navigated to in it opens downward instead of leaving the
screen. The same holds for the rest of an upward scroll once the reader presses
in that row (a pointer down, or Enter or Space), since what the press opens is
what they are looking at; other rows keep the correction. An explicit navigation (to a message, a reply or the
latest) is written before its scroll event reaches the virtualizer, whose offset
and direction still describe the position before the jump; until that event
arrives, only rows entirely above are corrected, and while scrolling up only
under WebKit compensation, as before this rule. The browser regression loads an
image mid-gesture above the viewport and across the top edge, one across the top
edge at rest, and grows a message right after a jump to a reply in it, a press
on that reply, or a press on the next message, mid-gesture.

Message images reserve a responsive box from attachment dimensions, with the loading
placeholder overlaid inside it. Keep the border on the frame: a border on the image
can change portrait/landscape sizing when intrinsic dimensions become available.

No row may change height after it mounts because of data loaded later. Text may
wrap, but only from what is known at mount; reserve the space for anything fetched,
or keep it to one line. A request-to-join row wraps its sentence from the
requester's name stored on the event (older events show the email), as mentions do,
and keeps its answer line at the buttons' height (36px on touch) in every state,
including while the request loads. Its backend-free desktop/phone regression is
`bunx playwright test --config src/features/channel/browser-test/playwright.config.ts`.

Message IDs also key Solid's rendered components, preserving editors and expanded
threads across pagination. `Key` owns each row's virtual-item accessor; a shared
map lookup can disappear while a queued measurement effect is still running.
Measurement effects track index changes and register rows in a microtask after child
effects fill their Markdown, still before paint. Measuring the empty shell can
temporarily shrink the sizer and clamp the browser scroll position, especially
with floating mobile insets. Rows registered in the same tick are measured
together: every height is read from one layout, then the resizes are applied and
only the last scroll correction is written. Measuring row by row interleaves
reads with sizer and scroll writes and forces a full list layout per row, which
cost a channel open over 100ms. Later size changes belong to ResizeObserver.
The end offset comes from the virtualizer's own sizes, `max(0, total - viewport)`,
not `scrollHeight`: the scroller holds only the sizer, and reading the DOM there
forced a layout of just-mounted rows on every scroll to latest, reconcile frame,
and end check.
`targetId` keeps the pending thread mounted for precise navigation to nested replies;
only the list translates that ID into a virtual index. Snapshot
restoration pairs the offset with `takeSnapshot()`.
Native scroll events extend existing user intent through momentum, rather than
expiring 300ms after finger release. History requests start within three viewport
heights (at least 800px) on other browsers and still require user intent there.
Safari/iOS proactively fill six viewport heights of older history, including after
initial positioning and explicit navigation, so idle-time prepends establish native
scroll headroom before the next gesture. Each new oldest key rearms the request if
the buffer is still short; once full, loading stops. The paginator guards against
concurrent requests and stops at the actual beginning of history.

This retains the normal top-origin scroller and its bottom-pinning behavior. It
reduces pagination stops, but a fling can still exhaust the native headroom that
existed when it started: prepends during momentum remain visually compensated
until idle or the boundary. This is a bounded preloading strategy, not a guarantee
of uninterrupted scrolling through arbitrarily many pages.

On iOS, sending clears the composer once and commits that clear before restoring
focus in the same task. Blur still terminates the dictation session, but refocusing
must not wait until the next animation frame, which permits the virtual keyboard
to hide and resize the chat. Only refocus when that editor was focused before the
clear; an asynchronous completion must not steal focus after the user leaves.
