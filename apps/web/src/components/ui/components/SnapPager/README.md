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
- All seven frames stay laid out. When a fling crosses the mounted window
  between samples, recycle slots around the new physical position. Leave
  `scrollLeft` alone during contact and native touch momentum.
- Buttons and keyboard use `next`, `previous`, or relative `goTo`. A command
  during touch motion waits for idle. A date reset relabels the visible slot
  immediately and defers physical alignment. Desktop commands still supersede
  momentum and suppress stale offsets until quiet or a fresh contact.
- Desktop wheel or mouse motion aligns to the nearest page after quiet.
  Touch keeps mandatory native snapping.
- `onSettle` reports the distance since the last settled position. Idle commands
  settle immediately. A fresh contact or rising wheel impulse calls
  `onNavigationCancel`, including when only the caller has a deferred date
  request. Settlement callbacks can replace or reset navigation; stale
  continuations do not run afterward.
- Locking disables paging. Unlocking realigns after native motion ends.
- Desktop keeps 2,001 stationary snap targets. Touch uses 121. After ten
  pages of travel, recenter at idle without changing the date. Idle normally
  requires 350 ms of quiet after release. Within three pages of either edge,
  a native `scrollend` at the exact snap point followed by an unchanged frame
  also qualifies. New contact or movement invalidates that signal.
