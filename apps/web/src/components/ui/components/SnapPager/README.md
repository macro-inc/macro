# SnapPager

Seven persistent calendar slots over a native horizontal snap track.

```tsx
import { For } from 'solid-js';
import { createSnapPager, SnapPager } from '@ui/components/SnapPager/SnapPager';

const pager = createSnapPager();

<SnapPager.Root controller={pager}>
  <SnapPager.Viewport>
    <For each={pager.pages()}>
      {(page) => <SnapPager.Page page={page}>{renderPage(page.position())}</SnapPager.Page>}
    </For>
  </SnapPager.Viewport>
</SnapPager.Root>
```

## Contract

Options: `onNavigationCancel` and `onSettle`.

Controller: `pages`, `activePage`, `position`, `fractionalPosition`,
`targetPosition`, `phase`, `nativeScrolling`, `canStep`, `next`, `previous`,
`goTo`, `reset`, `locked`, `setLocked`, `resize`, and `attachViewport`.
Page descriptors expose a stable `key` and a changing logical `position`.
`trackOrigin` places slots on the physical track.
`Page.inert` optionally overrides interaction ownership for decorative projections.
Keep static page content inert throughout movement; enable only settled controls.

- Native touch and desktop trackpad gestures use the same snap track. Stationary
  snap markers retain their DOM identity while the seven mounted slots are
  reassigned on every scroll or frame sample, including during momentum.
- Wheel input waits for 8px of accumulated movement and locks horizontal only
  when horizontal distance is greater than 1.5 times vertical distance. Pending and
  vertical bursts keep the live vertical scroll owner mounted, including momentum.
  The listener stays passive. Scroll-only input waits one frame for wheel evidence;
  rejected cross-axis drift resets only after quiet, without navigation callbacks.
- `fractionalPosition` follows the viewport continuously; `position` rounds to
  the nearest page. Assign content from `page.position()` without waiting for
  settlement. `nativeScrolling()` stays true until a native gesture is idle.
- Slot positions use direct offsets, not inherited CSS custom properties. All
  seven page frames stay laid out, including both safety edges. During touch
  motion, an offset beyond the mounted window clamps to its last complete frame
  before recycling extends three pages ahead; normal in-window motion is unchanged.
- Buttons and keyboard use `next`, `previous`, or relative `goTo` to switch the
  logical position and align the track immediately, without a full-page animation.
  The host owns any brief entry animation and reduced-motion behavior. Rapid
  commands advance immediately. Commands supersede active native momentum;
  stale momentum stays suppressed until physical quiet or a fresh contact.
- Native motion does not write `scrollLeft` while held or moving, except the
  touch safety clamp and rebasing on a complete page at the touch track edge.
  After desktop wheel or mouse motion is quiet, a fractional resting offset
  realigns to the nearest page. Touch keeps mandatory native snapping, and
  queued commands take priority over that correction. Idle track-boundary
  recentering, programmatic navigation, resize, and reset also own offset changes.
- `onSettle` reports the distance since the last settled position. Programmatic
  movement settles immediately; native wheel and pointer movement still
  waits for quiet. A fresh contact or rising wheel impulse calls
  `onNavigationCancel`, including when only the caller has a deferred date
  request. Settlement callbacks can replace or reset navigation; stale
  continuations do not run afterward.
- Locking disables paging. Unlocking realigns after native motion ends.
- Desktop keeps 2,001 stationary snap targets. Touch uses 41, recenters
  at idle after ten pages and can rebase at a fully aligned page near
  either edge during a long sequence of flings. Neither changes the date.
