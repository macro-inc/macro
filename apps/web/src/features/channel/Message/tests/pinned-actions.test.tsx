/**
 * @vitest-environment jsdom
 */

import type { MessageData } from '@core/messages/types';
import { fireEvent, render, waitFor } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PinnedActions } from '../PinnedActions';
import { Root } from '../Root';

const message: MessageData = {
  id: 'message-1',
  content: 'hello there',
  sender_id: 'user-2',
  created_at: '2026-02-25T00:00:00.000Z',
  updated_at: '2026-02-25T00:00:00.000Z',
  attachments: [],
  reactions: [],
};

const LINK = 'https://macro.com/app/channel/channel-1?message_id=message-1';

const writeText = vi.fn<(text: string) => Promise<void>>();

beforeEach(() => {
  writeText.mockReset();
  writeText.mockResolvedValue(undefined);
  vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

function renderActions(
  data: MessageData,
  onOpen = vi.fn(),
  onClickMessage = vi.fn()
) {
  const view = render(() => (
    <Root message={data} onClick={onClickMessage}>
      <PinnedActions link={LINK} onOpen={onOpen} />
    </Root>
  ));
  const button = (action: string) =>
    view.container.querySelector<HTMLButtonElement>(
      `[data-message-action="${action}"]`
    );
  return { ...view, button, onOpen, onClickMessage };
}

describe('PinnedActions', () => {
  it('shows open, copy text and copy link without hovering', () => {
    const { button } = renderActions(message);

    expect(button('open')).not.toBeNull();
    expect(button('copy-message-text')).not.toBeNull();
    expect(button('copy-link')).not.toBeNull();
  });

  it('opens the message without also clicking the message row', () => {
    const { button, onOpen, onClickMessage } = renderActions(message);

    fireEvent.click(button('open')!);

    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onClickMessage).not.toHaveBeenCalled();
  });

  it('copies the message text and its link', async () => {
    const { button, onClickMessage } = renderActions(message);

    fireEvent.click(button('copy-message-text')!);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('hello there'));

    fireEvent.click(button('copy-link')!);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(LINK));
    expect(onClickMessage).not.toHaveBeenCalled();
  });

  it('offers no copy text for a message without text', () => {
    const { button } = renderActions({ ...message, content: '' });

    expect(button('copy-message-text')).toBeNull();
    expect(button('copy-link')).not.toBeNull();
  });
});
