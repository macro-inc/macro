import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { makeEventListener } from '@solid-primitives/event-listener';
import { type Accessor, createSignal } from 'solid-js';

/** Whether the person is looking at this thread: its tab is visible and, in a split layout, its split is the active one. */
export function createThreadPresence(): Accessor<boolean> {
  const panel = useSplitPanel();
  const visibility = () => document.visibilityState === 'visible';
  const [visible, setVisible] = createSignal(visibility());
  makeEventListener(document, 'visibilitychange', () =>
    setVisible(visibility())
  );
  return () => visible() && (panel?.handle.isActive() ?? true);
}
