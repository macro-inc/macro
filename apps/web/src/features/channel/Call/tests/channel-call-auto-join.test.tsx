import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { ChannelCallAutoJoin } from '../ChannelCallAutoJoin';
import { ChannelCallTab } from '../ChannelCallTab';
import type { CallJoinIntent } from '../call-lifecycle';

const call = vi.hoisted(() => ({
  isJoining: (): boolean => false,
  joinCall: vi.fn(),
  setActiveTab: vi.fn(),
  joinError: (_callId?: string): string | null => null,
  connectedCallId: (): string | null => null,
}));
vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/featureFlags')>()),
  ENABLE_CALLS: true,
}));
vi.mock('@channel/Channel/ChannelTabContext', () => ({
  useChannelTab: () => ({ setActiveTab: call.setActiveTab }),
}));
vi.mock('../use-call', () => ({
  useCall: (
    _channelId: () => string,
    options?: { onJoin?: () => void; callId?: () => string | undefined }
  ) => ({
    ...call,
    joinCall: (source: string, intent: CallJoinIntent) => {
      options?.onJoin?.();
      return call.joinCall(source, intent);
    },
    isLeaving: () => false,
    isInThisChannel: () => !!call.connectedCallId(),
    joinError: () => call.joinError(options?.callId?.()),
    callCtx: { activeCallId: () => call.connectedCallId() },
  }),
}));
vi.mock('@core/context/channels', () => ({
  useChannel: () => () => undefined,
}));
vi.mock('@core/component/UserGroup', () => ({ UserGroup: () => null }));
vi.mock('@queries/call/call', () => ({
  useActiveCallQuery: () => ({ data: { callId: 'replacement-call' } }),
  useLiveCallRecordQuery: () => ({ data: { participants: [] } }),
}));
vi.mock('../CallOverlay', () => ({
  CallOverlay: () => <div data-testid="live-call" />,
}));
vi.mock('../discussion/CallDiscussionContent', () => ({
  CallDiscussionContent: () => null,
}));
vi.mock('../views/ActiveCallHeader', () => ({ ActiveCallHeader: () => null }));

afterEach(() => {
  cleanup();
  call.connectedCallId = () => null;
  call.joinError = () => null;
});

it('retains a newer navigation target while an earlier join fails', async () => {
  const first: CallJoinIntent = { kind: 'join', callId: 'first-call' };
  const second: CallJoinIntent = { kind: 'join', callId: 'second-call' };
  const [intent, setIntent] = createSignal<CallJoinIntent | undefined>(first);
  const [joining, setJoining] = createSignal(false);
  call.isJoining = joining;
  let rejectFirst!: (error: Error) => void;
  let resolveSecond!: () => void;
  call.joinCall.mockImplementationOnce(() => {
    setJoining(true);
    return new Promise<void>((_, reject) => {
      rejectFirst = reject;
    });
  });
  call.joinCall.mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        resolveSecond = resolve;
      })
  );
  const handled = vi.fn(() => setIntent(undefined));
  const view = render(() => (
    <ChannelCallAutoJoin
      channelId="channel-id"
      pendingJoinCall={intent}
      onHandled={handled}
    />
  ));
  await waitFor(() => expect(call.joinCall).toHaveBeenCalledTimes(1));
  setIntent(second);
  expect(handled).not.toHaveBeenCalled();
  rejectFirst(new Error('First call ended'));
  setJoining(false);
  await waitFor(() => expect(call.joinCall).toHaveBeenCalledTimes(2));
  expect(call.joinCall).toHaveBeenLastCalledWith('deep_link', second);
  expect(handled).not.toHaveBeenCalled();
  resolveSecond();
  await waitFor(() => expect(handled).toHaveBeenCalledOnce());
  view.unmount();
});

it('joins only the selected waiting-room session after an explicit Join', async () => {
  call.isJoining = () => false;
  call.joinCall.mockReset();
  render(() => (
    <ChannelCallTab channelId="channel-id" callId="selected-call" />
  ));
  expect(call.joinCall).not.toHaveBeenCalled();

  await userEvent.click(screen.getByRole('button', { name: 'Join call' }));
  expect(call.joinCall).toHaveBeenCalledExactlyOnceWith('user', {
    kind: 'join',
    callId: 'selected-call',
  });
});

it('retains same-session retries without leaking a failure to another waiting room', async () => {
  const [error, setError] = createSignal<string | null>(null);
  const [callId, setCallId] = createSignal('selected-call');
  const [connected, setConnected] = createSignal<string | null>(null);
  call.connectedCallId = connected;
  call.isJoining = () => false;
  let failedCallId: string | undefined;
  call.joinError = (target) => (target === failedCallId ? error() : null);
  call.setActiveTab.mockClear();
  call.joinCall.mockReset();
  call.joinCall.mockImplementation(
    async (_source: string, intent: CallJoinIntent) => {
      failedCallId = intent.kind === 'join' ? intent.callId : undefined;
      setError('Selected call ended');
      throw new Error('Selected call ended');
    }
  );
  render(() => <ChannelCallTab channelId="channel-id" callId={callId()} />);
  await userEvent.click(screen.getByRole('button', { name: 'Join call' }));
  expect(call.setActiveTab).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
  expect(call.joinCall).toHaveBeenLastCalledWith('user', {
    kind: 'join',
    callId: 'selected-call',
  });

  setCallId('replacement-call');
  await userEvent.click(screen.getByRole('button', { name: 'Join call' }));
  expect(call.joinCall).toHaveBeenLastCalledWith('user', {
    kind: 'join',
    callId: 'replacement-call',
  });

  // Joining through another control must replace this room's retained error.
  setConnected('replacement-call');
  setError(null);
  expect(screen.getByTestId('live-call')).toBeTruthy();
  setConnected(null);
  expect(screen.getByRole('button', { name: 'Join call' })).toBeTruthy();
  call.connectedCallId = () => null;
});

it('restores the selected failure after remounting its waiting room', () => {
  call.joinError = (target) =>
    target === 'selected-call' ? 'Selected call ended' : null;
  const view = render(() => (
    <ChannelCallTab channelId="channel-id" callId="selected-call" />
  ));
  expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
  view.unmount();
  render(() => (
    <ChannelCallTab channelId="channel-id" callId="selected-call" />
  ));
  expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
});

it('does not replace another selected session with the active call in the same channel', () => {
  call.joinError = () => null;
  call.connectedCallId = () => 'another-call';
  render(() => (
    <ChannelCallTab channelId="channel-id" callId="selected-call" />
  ));
  expect(screen.getByRole('button', { name: 'Join call' })).toBeTruthy();
  expect(screen.queryByTestId('live-call')).toBeNull();
  call.connectedCallId = () => null;
});
