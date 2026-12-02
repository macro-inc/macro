import type { ChannelEntity } from '@entity';
import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  focusList: vi.fn(),
  focusSet: vi.fn(),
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
  useChannelsRail: () => ({
    list: { focus: { set: mocks.focusSet } },
    focusList: mocks.focusList,
    channelById: () => undefined,
  }),
}));

import { ChannelRailItemContextMenu } from './ChannelRailItems';

afterEach(cleanup);

// Delete moves the rail's focus to the next row before it restores; the
// restore must not send it back to the deleted channel.
it('gives the rail the keyboard back on its focused row after a dialog from its menu', () => {
  const channel = { type: 'channel', id: 'spruce' } as ChannelEntity;
  render(() => <ChannelRailItemContextMenu channel={channel} />);

  mocks.menuList?.restoreFocus?.('channel:birch');

  expect(mocks.focusList).toHaveBeenCalledOnce();
  expect(mocks.focusSet).not.toHaveBeenCalled();
});
