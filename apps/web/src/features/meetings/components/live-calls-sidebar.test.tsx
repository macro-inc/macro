import { ChannelsLiveCallsSidebar } from '@app/features/channels-view/live-calls-sidebar';
import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LiveCallsSidebar } from './live-calls-sidebar';

afterEach(cleanup);

const navigation = vi.hoisted(() => ({
  joined: false,
  quick: false,
  navigate: vi.fn(),
  openCall: vi.fn(),
  joinCall: vi.fn(),
}));

vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/featureFlags')>()),
  ENABLE_CALLS: true,
}));
vi.mock('@channel/Call/CallContext', () => ({
  useCallContextOptional: () => ({
    isInCall: () => navigation.joined,
    activeCallId: () => '01991b2a-f4e0-7000-a000-111111111111',
  }),
}));
vi.mock('@channel/Call/open-channel-call-tab', () => ({
  openChannelCallTab: navigation.openCall,
}));
vi.mock('@channel/Call/join-channel-call', () => ({
  joinChannelCall: navigation.joinCall,
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@core/context/channels', () => ({
  useChannelDirectory: () => ({
    lookup: () => ({ status: 'loaded', channel: { name: 'standup' } }),
  }),
}));
vi.mock('@queries/call/call', () => ({
  useActiveCallsQuery: () => ({
    data: [
      {
        callId: '01991b2a-f4e0-7000-a000-111111111111',
        channelId: 'channel-id',
      },
    ],
  }),
}));
vi.mock('@app/features/block-call/sidebar/incoming-calls', () => ({
  useVisibleIncomingCalls: () => () => [],
  dismissIncomingCallEverywhere: vi.fn(),
}));
vi.mock('../queries/active-quick-calls', () => ({
  useActiveQuickCallsSource: () => ({
    calls: () =>
      navigation.quick
        ? [
            {
              id: 'meeting-id',
              callId: '01991b2a-f4e0-7000-a000-111111111111',
              url: 'https://example.com/app/meet/join/invite-token',
            },
          ]
        : [],
  }),
}));
vi.mock('@solidjs/router', () => ({ useNavigate: () => navigation.navigate }));

beforeEach(() => {
  vi.clearAllMocks();
  navigation.joined = false;
  navigation.quick = false;
});

it('offers Open for a call the user is in and Join for the rest', async () => {
  const onSelect = vi.fn();
  render(() => (
    <LiveCallsSidebar
      calls={[
        { id: 'in', label: 'design', joined: true },
        { id: 'out', label: 'standup', joined: false },
      ]}
      onSelect={onSelect}
    />
  ));

  await userEvent.click(screen.getByRole('button', { name: 'Open design' }));
  expect(onSelect).toHaveBeenLastCalledWith(
    expect.objectContaining({ id: 'in' })
  );

  await userEvent.click(screen.getByRole('button', { name: 'Join standup' }));
  expect(onSelect).toHaveBeenLastCalledWith(
    expect.objectContaining({ id: 'out' })
  );
});

it('renders nothing without live calls', () => {
  render(() => <LiveCallsSidebar calls={[]} onSelect={vi.fn()} />);
  expect(screen.queryByText('Live')).toBeNull();
});

it('offers Dismiss only for ringing calls', async () => {
  const onSelect = vi.fn();
  const onDismiss = vi.fn();
  render(() => (
    <LiveCallsSidebar
      calls={[
        { id: 'ring', label: 'design', joined: false, ringing: true },
        { id: 'quiet', label: 'standup', joined: false },
      ]}
      onSelect={onSelect}
      onDismiss={onDismiss}
    />
  ));

  expect(screen.queryByRole('button', { name: 'Dismiss standup' })).toBeNull();
  await userEvent.click(screen.getByRole('button', { name: 'Dismiss design' }));
  expect(onDismiss).toHaveBeenCalledWith(
    expect.objectContaining({ id: 'ring' })
  );
  expect(onSelect).not.toHaveBeenCalled();
});

describe('Chat live call navigation', () => {
  it.each(['click', 'touch', 'Enter', 'Space'])(
    'opens the selected waiting room without joining on %s',
    async (activation) => {
      render(() => <ChannelsLiveCallsSidebar />);
      const row = screen.getByRole('button', { name: 'Join standup' });
      if (activation === 'click') {
        await userEvent.click(row);
      } else if (activation === 'touch') {
        await userEvent.pointer({ target: row, keys: '[TouchA]' });
      } else {
        row.focus();
        await userEvent.keyboard(activation === 'Enter' ? '{Enter}' : ' ');
      }
      await waitFor(() =>
        expect(navigation.openCall).toHaveBeenCalledWith('channel-id', {
          callId: '01991b2a-f4e0-7000-a000-111111111111',
        })
      );
      expect(navigation.joinCall).not.toHaveBeenCalled();
    }
  );

  it('returns to an already joined call without another join', async () => {
    navigation.joined = true;
    render(() => <ChannelsLiveCallsSidebar />);
    await userEvent.click(screen.getByRole('button', { name: 'Open standup' }));
    expect(navigation.openCall).toHaveBeenCalledWith('channel-id');
    expect(navigation.joinCall).not.toHaveBeenCalled();
  });

  it.each([false, true])(
    'opens quick calls through their meeting link (joined=%s)',
    async (joined) => {
      navigation.quick = true;
      navigation.joined = joined;
      render(() => <ChannelsLiveCallsSidebar />);
      await userEvent.click(
        screen.getByRole('button', {
          name: `${joined ? 'Open' : 'Join'} Call with someone`,
        })
      );
      expect(navigation.navigate).toHaveBeenCalledExactlyOnceWith(
        '/meet/join/invite-token'
      );
      expect(navigation.joinCall).not.toHaveBeenCalled();
      expect(navigation.openCall).not.toHaveBeenCalled();
    }
  );
});
