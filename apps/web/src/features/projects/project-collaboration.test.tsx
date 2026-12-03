import type { MessageData } from '@core/messages/types';
import type { MessageListItem, MessageParent } from '@service-storage/messages';
import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import { type Accessor, createSignal, type ParentProps } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ProjectDiscussion } from './project-collaboration';

const mocks = vi.hoisted(() => ({
  timeline: vi.fn(),
  link: vi.fn(),
  scroll: vi.fn(
    (_root: HTMLElement, _messageId: string, _options?: unknown) => () => {}
  ),
}));

vi.mock('@core/messages/scroll-to-rendered-target', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('@core/messages/scroll-to-rendered-target')
  >()),
  scrollToRenderedTarget: mocks.scroll,
}));

vi.mock('@channel/Input', () => ({
  ChannelInput: (props: {
    parent: MessageParent;
    input: { placeholder: string };
  }) => (
    <textarea
      aria-label={props.input.placeholder}
      data-parent-type={props.parent.type}
      data-parent-id={props.parent.id}
    />
  ),
}));
vi.mock('@channel/Input/message-payload', () => ({}));
vi.mock('@channel/use-channel-bot-mention-users', () => ({
  useMessageBotMentionUsers: () => [],
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({
    StaticMarkdownContext: (props: ParentProps) => props.children,
  })
);
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user' }));
vi.mock('@queries/messages/document-messages', () => ({
  useMessageLink: mocks.link,
}));
vi.mock('@queries/messages/mutations', () => ({
  useSendMessageMutation: () => ({}),
}));
vi.mock('@queries/messages/timeline', () => ({
  useMessageTimelineQuery: mocks.timeline,
}));
vi.mock('@core/messages/MessageThread', () => ({
  MessageThread: (props: {
    data: MessageListItem;
    buildLink?: (message: MessageData) => string;
    targetId?: string | null;
    onClearTarget?: () => void;
  }) => (
    <article
      data-target={props.targetId ?? undefined}
      onClick={props.onClearTarget}
    >
      <a href={props.buildLink?.(props.data)}>{props.data.content}</a>
    </article>
  ),
}));

const projectId = '01a0ca52-f1bc-7682-be89-7b12e79a0651';
const oldId = '01a0ca55-520e-7941-ae1b-847e0ead8fc2';
const newId = '01a0ca55-520e-7941-ae1b-847e0ead8fc3';

function message(id: string, content: string): MessageListItem {
  return {
    id,
    parent: { type: 'initiative', id: projectId },
    sender_id: 'user',
    content,
    mentions: [],
    attachments: [],
    reactions: [],
    created_at: '2026-09-09T00:00:00Z',
    updated_at: '2026-09-09T00:00:00Z',
    state: {
      root_id: id,
      user_id: 'user',
      resolved: false,
      anchor: null,
      created_at: '2026-09-09T00:00:00Z',
      updated_at: '2026-09-09T00:00:00Z',
    },
    thread: { preview: [], reply_count: 0, latest_reply_at: null },
  };
}

function setup(
  initialTargetId?: string,
  children?: Parameters<typeof ProjectDiscussion>[0]['children']
) {
  mocks.link.mockImplementation(
    (_parent: Accessor<MessageParent>, target: Accessor<string | null>) => ({
      messageId: target,
      rootId: target,
      resolved: () => true,
      error: () => null,
    })
  );
  mocks.timeline.mockReturnValue({
    isSuccess: true,
    data: {
      pages: [
        {
          entries: [
            { type: 'message', message: message(newId, 'New comment') },
            { type: 'message', message: message(oldId, 'Old comment') },
          ],
        },
      ],
    },
  });
  const [canWrite, setCanWrite] = createSignal(true);
  const [targetId, setTargetId] = createSignal(initialTargetId);
  const [requestKey, setRequestKey] = createSignal(0);
  const [scrollReady, setScrollReady] = createSignal(true);
  return {
    setCanWrite,
    setTargetId,
    setRequestKey,
    setScrollReady,
    ...render(() => (
      <ProjectDiscussion
        projectId={projectId}
        canWrite={canWrite()}
        targetId={targetId()}
        targetRequestKey={requestKey()}
        scrollReady={scrollReady()}
        children={children}
      />
    )),
  };
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe('project discussion uses the task conversation', () => {
  it('reads initiative comments in chronological order with the composer below', () => {
    const view = setup();
    const [parent] = mocks.timeline.mock.calls[0];
    expect(parent()).toEqual({ type: 'initiative', id: projectId });
    expect(view.getByRole('button', { name: /Discussion/ })).toBeTruthy();
    expect(view.queryByText('Activity')).toBeNull();
    const comments = view.getAllByRole('article');
    expect(comments.map((comment) => comment.textContent)).toEqual([
      'Old comment',
      'New comment',
    ]);
    const composer = view.getByRole('textbox');
    expect(composer.dataset.parentType).toBe('initiative');
    expect(composer.dataset.parentId).toBe(projectId);
    expect(
      comments[1].compareDocumentPosition(composer) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
  });

  it('removes the composer when project comment access is revoked', () => {
    const view = setup();
    expect(view.getByRole('textbox')).toBeTruthy();
    view.setCanWrite(false);
    expect(view.queryByRole('textbox')).toBeNull();
    expect(view.getAllByRole('article')).toHaveLength(2);
  });

  it('resolves discussion targets and builds project Overview links', () => {
    const view = setup(oldId);
    const [parent, target] = mocks.link.mock.calls[0];
    expect(parent()).toEqual({ type: 'initiative', id: projectId });
    expect(target()).toBe(oldId);
    const url = new URL(
      view.getByRole('link', { name: 'Old comment' }).getAttribute('href')!
    );
    expect(url.pathname).toBe(
      `/app/component/initiative-view~${projectId}~overview~${oldId}`
    );
  });

  it('re-aims the same comment without replacing the composer', () => {
    const view = setup(oldId);
    const comment = view.getByText('Old comment').closest('article')!;
    const composer = view.getByRole('textbox');
    fireEvent.input(composer, { target: { value: 'Unsent reply' } });
    fireEvent.click(comment);
    expect(comment.dataset.target).toBeUndefined();
    view.setRequestKey(1);
    expect(comment.dataset.target).toBe(oldId);
    expect(view.getByRole('textbox')).toBe(composer);
    expect((composer as HTMLTextAreaElement).value).toBe('Unsent reply');
  });

  it('dismisses a linked comment highlight without changing the loaded timeline', () => {
    const view = setup(oldId);
    const comment = view.getByText('Old comment').closest('article')!;
    expect(comment.dataset.target).toBe(oldId);

    fireEvent.click(comment);
    expect(comment.dataset.target).toBeUndefined();
    const [, target] = mocks.link.mock.calls[0];
    const [, around] = mocks.timeline.mock.calls[0];
    expect(target()).toBe(oldId);
    expect(around()).toBe(oldId);
    expect(view.getAllByRole('article')).toHaveLength(2);

    // An unrelated host update must not restore the highlight.
    view.setCanWrite(false);
    expect(comment.dataset.target).toBeUndefined();

    // Following another link, then returning, starts a new highlight.
    view.setTargetId(newId);
    const next = view.getByText('New comment').closest('article')!;
    expect(next.dataset.target).toBe(newId);
    fireEvent.click(next);
    expect(next.dataset.target).toBeUndefined();
    view.setTargetId(oldId);
    expect(comment.dataset.target).toBe(oldId);

    fireEvent.click(comment);
    view.setTargetId(undefined);
    view.setTargetId(oldId);
    expect(comment.dataset.target).toBe(oldId);
  });

  it('brings the linked comment into view once per link or re-aim', () => {
    const view = setup(oldId);
    const comment = view.getByText('Old comment').closest('article')!;
    expect(mocks.scroll).toHaveBeenCalledOnce();
    const [root, messageId] = mocks.scroll.mock.calls[0];
    expect(messageId).toBe(oldId);
    expect(root.contains(comment)).toBe(true);

    // Dismissing the highlight or an unrelated host update does not scroll.
    fireEvent.click(comment);
    view.setCanWrite(false);
    expect(mocks.scroll).toHaveBeenCalledOnce();

    view.setRequestKey(1);
    expect(mocks.scroll).toHaveBeenCalledTimes(2);
    view.setTargetId(newId);
    expect(mocks.scroll).toHaveBeenLastCalledWith(
      expect.anything(),
      newId,
      expect.anything()
    );
    view.setTargetId(undefined);
    expect(mocks.scroll).toHaveBeenCalledTimes(3);
  });

  it('leaves scrolling to a composed sheet and to an untargeted discussion', () => {
    setup();
    cleanup();
    setup(oldId, () => <p>sheet</p>);
    expect(mocks.scroll).not.toHaveBeenCalled();
  });

  it('waits for the description to lay out, unless the reader scrolls first', () => {
    const view = setup();
    view.setScrollReady(false);
    view.setTargetId(oldId);
    expect(mocks.scroll).not.toHaveBeenCalled();
    view.setScrollReady(true);
    expect(mocks.scroll).toHaveBeenCalledExactlyOnceWith(
      expect.anything(),
      oldId,
      expect.anything()
    );

    mocks.scroll.mockClear();
    view.setScrollReady(false);
    view.setRequestKey(1);
    window.dispatchEvent(new WheelEvent('wheel'));
    view.setScrollReady(true);
    expect(mocks.scroll).not.toHaveBeenCalled();
  });

  it('does not repeat a scroll that arrived when the description lays out again', () => {
    mocks.scroll.mockImplementationOnce((_root, _id, options) => {
      (options as { onSettled?: () => void } | undefined)?.onSettled?.();
      return () => {};
    });
    const view = setup(oldId);
    expect(mocks.scroll).toHaveBeenCalledOnce();
    view.setScrollReady(false);
    view.setScrollReady(true);
    expect(mocks.scroll).toHaveBeenCalledOnce();
  });

  it('still scrolls when the description lays out after ten seconds', () => {
    vi.useFakeTimers();
    try {
      const view = setup();
      view.setScrollReady(false);
      view.setTargetId(oldId);
      vi.advanceTimersByTime(30_000);
      view.setScrollReady(true);
      expect(mocks.scroll).toHaveBeenCalledExactlyOnceWith(
        expect.anything(),
        oldId,
        expect.anything()
      );
    } finally {
      vi.useRealTimers();
    }
  });
});
