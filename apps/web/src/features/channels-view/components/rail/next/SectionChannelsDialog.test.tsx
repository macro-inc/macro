/**
 * @vitest-environment jsdom
 */

import { ChannelDirectoryProvider } from '@core/context/channels';
import {
  type ChannelDirectory,
  channelDirectoryState,
  lookupChannel,
} from '@queries/channel/directory';
import type { DirectoryChannel } from '@queries/channel/directory-core';
import { directoryChannel } from '@queries/channel/tests/directory-channel';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import { cleanup, fireEvent, render, waitFor } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { SectionChannelsPicker } from './SectionChannelsDialog';

const LABEL: ChannelLabel = {
  id: 'label',
  name: 'Section',
  channelCount: 1,
  channelIds: ['in-section'],
  createdAt: '2026-11-01T00:00:00+00:00',
  updatedAt: '2026-11-01T00:00:00+00:00',
  sortOrder: 0,
};

beforeEach(() => {
  // jsdom lays nothing out, so the picker's windowed list would draw nothing.
  // Report a row's height for each element it measures and give elements a
  // layout parent; it then draws the rows that fit.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly report: ResizeObserverCallback) {}
      observe(target: Element) {
        queueMicrotask(() =>
          this.report(
            [
              { target, contentRect: new DOMRect(0, 0, 320, 36) },
            ] as ResizeObserverEntry[],
            this
          )
        );
      }
      unobserve() {}
      disconnect() {}
    }
  );
  vi.spyOn(HTMLElement.prototype, 'offsetParent', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.parentElement;
    }
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A directory still filling, as on a cold cache. */
function coldDirectory(channels: readonly DirectoryChannel[]) {
  const [listed, setListed] = createSignal(channels);
  const state = () => channelDirectoryState(listed(), [], false);
  const directory: ChannelDirectory = {
    channels: () => state().joined,
    complete: () => false,
    lookup: (channelId) => lookupChannel(state(), {}, channelId),
    readComplete: () => new Promise(() => {}),
    failed: () => false,
    retry: () => {},
    recordView: () => {},
    viewsCurrent: () => true,
    removalsCurrent: () => true,
  };
  return { directory, setListed };
}

it('adds a channel chosen while the directory is still filling', async () => {
  const cold = coldDirectory([
    directoryChannel('in-section'),
    directoryChannel('listed'),
  ]);
  const onConfirm = vi.fn(async (_ids: string[]) => [] as string[]);
  const onClose = vi.fn();
  const view = render(() => (
    <ChannelDirectoryProvider directory={cold.directory}>
      <SectionChannelsPicker
        label={LABEL}
        onConfirm={onConfirm}
        onClose={onClose}
      />
    </ChannelDirectoryProvider>
  ));

  // What it has so far, already-assigned channels left out, and the rest
  // still loading.
  const listed = await view.findByText('channel listed');
  expect(view.queryByText('channel in-section')).toBeNull();
  expect(view.getByText('Loading channels…')).toBeTruthy();
  fireEvent.click(listed);

  // A channel that arrives later is listed but not chosen.
  cold.setListed((channels) => [...channels, directoryChannel('late')]);
  expect(await view.findByText('channel late')).toBeTruthy();

  fireEvent.click(view.getByRole('button', { name: 'Add 1 channel' }));
  await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  // Additions only: what the viewer chose, never the unfinished rest.
  expect(onConfirm).toHaveBeenCalledExactlyOnceWith(['listed']);
});
