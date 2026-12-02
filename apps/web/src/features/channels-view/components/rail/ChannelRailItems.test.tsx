import type { ChannelEntity } from '@entity';
import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  focusRailRow: vi.fn(() => true),
  menuList: undefined as
    | undefined
    | { restoreFocus?: (entityId?: string) => unknown },
}));

vi.mock('@app/features/next-soup/actions', () => ({
  toEntityActionListState: (options: object) => options,
}));
vi.mock('@app/features/soup/SoupEntityContextMenu', () => ({
  SoupEntityContextMenu: (props: {
    list: { restoreFocus?: (entityId?: string) => unknown };
  }) => {
    mocks.menuList = props.list;
    return null;
  },
}));
vi.mock('./ChannelsRailContext', () => ({
  useChannelsRail: () => ({ list: {}, channelById: () => undefined }),
}));
vi.mock('../../channels-view-context', () => ({
  useChannelsView: () => ({ focusRailRow: mocks.focusRailRow }),
}));

import { ChannelRailItemContextMenu } from './ChannelRailItems';

afterEach(cleanup);

it('gives the rail the keyboard back on the channel after a dialog from its menu', () => {
  const channel = { type: 'channel', id: 'spruce' } as ChannelEntity;
  render(() => <ChannelRailItemContextMenu channel={channel} />);

  mocks.menuList?.restoreFocus?.('spruce');

  expect(mocks.focusRailRow).toHaveBeenCalledExactlyOnceWith('spruce');
});
