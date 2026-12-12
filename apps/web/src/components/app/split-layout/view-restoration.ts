import {
  type Entry,
  type SplitLocation,
  usePane,
  useSplitRouter,
} from '@app/lib/split-router';
import { createComputed, on, onCleanup, useContext } from 'solid-js';
import { SplitLayoutContext } from './context';
import type { EntryState, SplitContent } from './layoutManager';
import { useSplitPanelOrThrow } from './layoutUtils';
import { splitContentFromLocation } from './split-router/legacy-route';
import { viewRestorationKey } from './view-restoration-key';
import type { RetainedViewState } from './view-state';

/** Opt this view into resuming its last location and captured entry-state slices. */
export function useViewRestoration(
  key?: string,
  options?: {
    shouldCapture?: (content: SplitContent) => boolean;
    /**
     * The entry state a resume restores, from the one captured at `location`.
     * Return a new object: `state` is the history entry's own.
     */
    resumeState?: (
      state: EntryState | undefined,
      location: SplitLocation
    ) => EntryState | undefined;
  }
): void {
  const layout = useContext(SplitLayoutContext);
  if (!layout) throw new Error('View restoration requires SplitLayoutProvider');
  const { handle } = useSplitPanelOrThrow();
  const pane = usePane();
  const router = useSplitRouter();
  const entry = () => router.entry(pane());
  if (!entry()) throw new Error('View restoration requires a router entry');
  function capture(entry: Entry): RetainedViewState | undefined {
    const content = handle.content();
    if (content.type !== 'component') return;
    if (options?.shouldCapture && !options.shouldCapture(content)) return;
    handle.captureEntryState();
    const entryState = handle.currentEntryState();
    return {
      location: entry.location,
      routeState: entry.state,
      entryState: options?.resumeState
        ? options.resumeState(entryState, entry.location)
        : entryState,
      params: content.preserveParams ? content.params : undefined,
      preserveParams: content.preserveParams,
    };
  }

  let retention:
    | ReturnType<typeof layout.manager.viewState.register>
    | undefined;
  let registeredKey: string | undefined;
  createComputed(
    on(entry, (current) => {
      const id = current
        ? (key ??
          viewRestorationKey(
            splitContentFromLocation(current.location).id,
            current.location
          ))
        : undefined;
      if (id !== registeredKey) {
        retention?.dispose();
        retention = id
          ? layout.manager.viewState.register(id, handle.id, entry, capture)
          : undefined;
        registeredKey = id;
      }
    })
  );
  onCleanup(() => retention?.dispose());
  // Descendant navigation can switch Tasks and Projects without unmounting
  // this workspace. Capture its old entry before any such navigation commits.
  onCleanup(
    router.registerGuard(
      pane(),
      Number.MAX_SAFE_INTEGER,
      ({ from, onCommit }) => {
        const publish = retention?.remember(from);
        if (publish) onCommit(publish);
        return true;
      },
      { search: ['tasks', 'projects'] }
    )
  );
}
