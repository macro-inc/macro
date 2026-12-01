import { fireEvent, render } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createComposeContext } from '../../email-compose/tests/capabilities';
import type { EmailMessage } from '../../email-message/core/email-message';
import { useEmailThreadState } from '../context/email-thread-state-context';
import type { EmailThreadDraftReply } from '../context/email-thread-view-context';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { BottomReplyButtons } from './bottom-reply-buttons';
import { EmailThreadSurface } from './email-thread-surface';

vi.mock('./email-thread', () => ({
  EmailThreadView: (props: { header?: JSX.Element }) => <>{props.header}</>,
}));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => null }));

const RENDERING = {
  theme: () => ({
    inkL: 0,
    inkC: 0,
    inkH: 0,
    panelL: 1,
    accentL: 0,
    accentC: 0,
    accentH: 0,
  }),
  resolveImages: async () => {},
};

let unmount: (() => void) | undefined;
beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  unmount?.();
  vi.unstubAllGlobals();
});

function setup(options: {
  touch?: boolean;
  messages: EmailMessage[];
  draftReply?: Partial<EmailThreadDraftReply>;
}) {
  const [writing, setWriting] = createSignal(false);
  const draft = vi.fn();
  const draftReply: EmailThreadDraftReply = {
    available: () => true,
    writing,
    offline: () => false,
    draft,
    saved: () => [],
    opensItself: () => true,
    ...options.draftReply,
  };
  const threadContext = {
    ...createThreadContext({ thread: () => thread(options.messages) }),
    isTouch: () => options.touch ?? false,
  };
  let composerOpen: () => boolean = () => false;
  const Buttons = () => {
    const state = useEmailThreadState();
    composerOpen = state.mobileReplyComposer.open;
    const last = state.messages.list().at(-1);
    return last ? <BottomReplyButtons lastMessage={last} /> : null;
  };
  const view = render(() => (
    <EmailThreadSurface
      title="Coffee next week?"
      threadId={() => 'thread'}
      context={{
        thread: threadContext,
        draftReply,
        compose: createComposeContext(),
        rendering: {},
      }}
      emailRendering={RENDERING}
      header={<Buttons />}
    />
  ));
  unmount = view.unmount;
  return { view, draft, setWriting, composerOpen: () => composerOpen() };
}

const received = () => message('received', { thread_db_id: 'thread' });
const draftTo = (id: string) =>
  message('reply-draft', {
    thread_db_id: 'thread',
    is_draft: true,
    replying_to_id: id,
  });

describe('Draft reply in the reply row', () => {
  it('asks for a draft from the desktop reply bar and shows it writing', async () => {
    const state = setup({ messages: [received()] });
    fireEvent.click(state.view.getByRole('button', { name: 'Draft reply' }));
    expect(state.draft).toHaveBeenCalledOnce();

    state.setWriting(true);
    const writing = await state.view.findByRole('button', {
      name: 'Writing a reply…',
    });
    expect(writing).toHaveProperty('disabled', true);
  });

  it('is not offered once the latest message has a reply draft', () => {
    const state = setup({ messages: [received(), draftTo('received')] });
    expect(
      state.view.queryByRole('button', { name: 'Draft reply' })
    ).toBeNull();
  });

  it('is not offered where Draft reply is unavailable', () => {
    const state = setup({
      messages: [received()],
      draftReply: { available: () => false },
    });
    expect(
      state.view.queryByRole('button', { name: 'Draft reply' })
    ).toBeNull();
  });

  it('is disabled offline', () => {
    const state = setup({
      messages: [received()],
      draftReply: { offline: () => true },
    });
    expect(
      state.view.getByRole('button', { name: 'Draft reply' })
    ).toHaveProperty('disabled', true);
  });

  it('offers the Draft pill on touch', () => {
    const state = setup({ touch: true, messages: [received()] });
    fireEvent.click(state.view.getByRole('button', { name: 'Draft reply' }));
    expect(state.draft).toHaveBeenCalledOnce();
  });

  it('opens a draft written ahead of time from Draft ready on touch', () => {
    const state = setup({
      touch: true,
      messages: [received(), draftTo('received')],
      draftReply: { opensItself: () => false },
    });
    expect(state.composerOpen()).toBe(false);
    expect(
      state.view.queryByRole('button', { name: 'Draft reply' })
    ).toBeNull();
    fireEvent.click(state.view.getByRole('button', { name: 'Draft ready' }));
    expect(state.composerOpen()).toBe(true);
  });
});
