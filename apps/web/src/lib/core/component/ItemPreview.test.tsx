import type { PreviewItem } from '@queries/preview';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ItemPreview } from './ItemPreview';

const mocks = vi.hoisted(() => ({
  preview: undefined as PreviewItem | undefined,
  orchestrator: { id: 'orchestrator' },
  navigateToChannelMessage: vi.fn(async () => {}),
  replaceOrInsertSplit: vi.fn(() => ({ activate: () => {} })),
  insertSplit: vi.fn(() => ({ activate: () => {} })),
}));

vi.mock('@queries/preview', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/preview')>()),
  enqueuePreviewWakeup: () => {},
  useItemPreview: () => [
    () => mocks.preview,
    { documentProperties: () => undefined },
  ],
}));

vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({ getOrchestrator: () => mocks.orchestrator }),
}));

vi.mock('@block-channel/utils/link', () => ({
  navigateToChannelMessage: mocks.navigateToChannelMessage,
}));

vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({
    replaceOrInsertSplit: mocks.replaceOrInsertSplit,
    insertSplit: mocks.insertSplit,
  }),
}));

vi.mock('./HoverCard', () => ({
  HoverCard: (props: { trigger: JSX.Element }) => <>{props.trigger}</>,
}));

vi.mock('./DocumentPreview', () => ({ PopupPreview: () => null }));

vi.mock('./EntityIcon', () => ({
  EntityIcon: () => null,
  getPreviewItemIconType: () => 'channel',
}));

vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

function channelPreview(threadId?: string): PreviewItem {
  return {
    id: 'channel-id',
    type: 'channel',
    access: 'access',
    loading: false,
    rawName: 'general',
    name: 'general',
    messageContext: threadId
      ? ({ thread_id: threadId } as never)
      : ({} as never),
  };
}

describe('ItemPreview channel messages', () => {
  it('opens a channel message at that message', () => {
    mocks.preview = channelPreview();
    render(() => (
      <ItemPreview type="channel" id="channel-id" messageId="message-id" />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'general' }));
    expect(mocks.navigateToChannelMessage).toHaveBeenCalledWith(
      mocks.orchestrator,
      'channel-id',
      'message-id',
      undefined,
      { preferNewSplit: true }
    );
    expect(mocks.insertSplit).not.toHaveBeenCalled();
  });

  it('opens a reply inside its thread', () => {
    mocks.preview = channelPreview('root-id');
    render(() => (
      <ItemPreview type="channel" id="channel-id" messageId="reply-id" />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'general' }));
    expect(mocks.navigateToChannelMessage).toHaveBeenCalledWith(
      mocks.orchestrator,
      'channel-id',
      'reply-id',
      'root-id',
      { preferNewSplit: true }
    );
  });

  it('opens a channel without a message as before', () => {
    mocks.preview = channelPreview();
    render(() => <ItemPreview type="channel" id="channel-id" />);
    fireEvent.click(screen.getByRole('button', { name: 'general' }));
    expect(mocks.navigateToChannelMessage).not.toHaveBeenCalled();
    expect(mocks.insertSplit).toHaveBeenCalledWith({
      type: 'channel',
      id: 'channel-id',
    });
  });
});
