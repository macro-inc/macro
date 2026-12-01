# SnapPager

Seven persistent calendar slots over a 2,001-position native horizontal snap track.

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
- Slot positions use direct offsets, not inherited CSS custom properties. Pages
  farther than two viewports retain their DOM under `content-visibility: hidden`;
  adjacent pages are laid out before they enter the viewport.
- Buttons and keyboard use `next`, `previous`, or relative `goTo`. The first
  command uses a 180ms cubic ease-out on the existing frame sampler, settling
  at its final frame instead of waiting 350ms for native quiet. Snap is suspended
  only during this controlled animation and restored on completion or takeover.
  Reduced motion and rapid commands align immediately. Commands during native
  scrolling wait until native motion ends, then animate; `targetPosition` includes them.
- Native motion never writes `scrollLeft` while a gesture is held or moving.
  After desktop wheel or mouse motion is quiet, a fractional resting offset
  realigns to the nearest page. Touch keeps mandatory native snapping, and
  queued commands take priority over that correction. Idle track-boundary
  recentering, programmatic navigation, resize, and reset also own offset changes.
- `onSettle` reports the distance since the last settled position. Programmatic
  movement settles at its final frame; native wheel and pointer movement still
  waits for quiet. A fresh contact or rising wheel impulse calls
  `onNavigationCancel`, including when only the caller has a deferred date
  request. Settlement callbacks can replace or reset navigation; stale
  continuations do not run afterward.
- Locking disables paging. Unlocking realigns after native motion ends.
- The fixed snap markers add 2,001 lightweight DOM nodes. Measure slot updates,
  natural frames, and caller-owned interactive promotion/demotion separately.
