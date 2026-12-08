import '../../../src/index.css';
import { SectionChannelsPopover } from '@app/features/channels-view/components/rail/next/SectionChannelsDialog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import {
  type ChannelDirectory,
  channelDirectoryState,
  lookupChannel,
} from '@queries/channel/directory';
import type {
  DirectoryChannel,
  DirectoryChannelType,
} from '@queries/channel/directory-core';
import { directoryChannel } from '@queries/channel/tests/directory-channel';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

declare global {
  interface Window {
    /** The ids the picker asked to add, in the order it asked. */
    addedChannelIds?: string[];
  }
}

const params = new URLSearchParams(location.search);
/** Joined channels the viewer has: a large internal account has ~21,700. */
const CHANNEL_COUNT = Number(params.get('channels') ?? 21_700);
/** One in this many is a DM; the rest can go in a section. */
const DM_EVERY = Number(params.get('dmEvery') ?? 2);
const TYPES: DirectoryChannelType[] = ['public', 'private', 'team'];

function joinedChannels(): DirectoryChannel[] {
  return Array.from({ length: CHANNEL_COUNT }, (_, index) => {
    const id = `channel-${String(index).padStart(5, '0')}`;
    if (DM_EVERY > 0 && index % DM_EVERY === 0)
      return directoryChannel(id, {
        name: null,
        channelType: 'direct_message',
      });
    return directoryChannel(id, {
      name: `customer ${String(index).padStart(5, '0')}`,
      channelType: TYPES[index % TYPES.length],
      teamId: index % TYPES.length === 2 ? 'team' : null,
    });
  });
}

function fullDirectory(
  channels: readonly DirectoryChannel[]
): ChannelDirectory {
  const state = channelDirectoryState(channels, [], true);
  return {
    channels: () => state.joined,
    complete: () => true,
    lookup: (channelId) => lookupChannel(state, {}, channelId),
    readComplete: async () => state.joined,
    failed: () => false,
    retry: () => {},
    recordView: () => {},
    viewsCurrent: () => true,
    removalsCurrent: () => true,
  };
}

const LABEL: ChannelLabel = {
  id: 'section',
  name: 'Customers',
  channelCount: 1,
  channelIds: ['channel-00001'],
  createdAt: '2026-11-01T00:00:00+00:00',
  updatedAt: '2026-11-01T00:00:00+00:00',
  sortOrder: 0,
};

/** A section heading with the sidebar's `+`, at the rail's width. */
function SectionHeading() {
  const directory = fullDirectory(joinedChannels());
  const [open, setOpen] = createSignal(false);
  window.addedChannelIds = [];
  return (
    <ChannelDirectoryProvider directory={directory}>
      <div class="flex h-screen bg-panel text-ink">
        <div class="w-64 border-r border-edge-muted p-2">
          <SectionChannelsPopover
            label={LABEL}
            open={open()}
            onConfirm={async (ids) => {
              window.addedChannelIds?.push(...ids);
              return [];
            }}
            onClose={() => setOpen(false)}
          >
            <div class="flex items-center justify-between px-2 py-1 text-sm">
              {LABEL.name}
              <button
                type="button"
                aria-label="Add channels to Customers"
                onClick={() => setOpen(true)}
              >
                +
              </button>
            </div>
          </SectionChannelsPopover>
        </div>
      </div>
    </ChannelDirectoryProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <SectionHeading />, root);
