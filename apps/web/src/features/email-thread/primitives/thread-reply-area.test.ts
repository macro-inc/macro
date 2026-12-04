import { batch, createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import type { EmailMessage } from '../../email-message/core/email-message';
import { message } from '../tests/fixtures';
import { createThreadReplyArea } from './thread-reply-area';

const disposers: (() => void)[] = [];
afterEach(() => disposers.splice(0).forEach((dispose) => dispose()));

function setup(touch: boolean) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const parent = message('parent');
    const draft = message('draft', {
      is_draft: true,
      replying_to_id: 'parent',
    });
    const [threadId, setThreadId] = createSignal('first');
    const [messages, setMessages] = createSignal([parent]);
    const [allMessages, setAllMessages] = createSignal([parent, draft]);
    const [drafts, setDrafts] = createSignal<Record<string, EmailMessage>>({
      parent: draft,
    });
    const [owner, setOwner] = createSignal(true);
    const [settled, setSettled] = createSignal(true);
    const [bottomOpen, setBottomOpen] = createSignal(false);
    const [mobileId, setMobileId] = createSignal<string>();
    const area = createThreadReplyArea({
      threadId,
      isTouch: () => touch,
      messages,
      allMessages,
      canCompose: owner,
      drafts: {
        getDraftForMessage: (id) => drafts()[id],
        initialDraftsSettled: settled,
      },
      bottomReply: { open: bottomOpen, setOpen: setBottomOpen },
      mobileReply: {
        open: () => mobileId() !== undefined,
        close: () => setMobileId(undefined),
      },
    });
    return {
      area,
      draft,
      openMobile: setMobileId,
      bottomOpen,
      mobileId,
      setThreadId,
      setMessages,
      setAllMessages,
      setDrafts,
      setOwner,
      setSettled,
    };
  });
}

describe('thread reply placement', () => {
  it('opens cached drafts inline on desktop without the thread reset overriding them', () => {
    const state = setup(false);
    expect(state.bottomOpen()).toBe(true);
    const next = message('next');
    const nextDraft = message('next-draft', {
      is_draft: true,
      replying_to_id: 'next',
    });
    batch(() => {
      state.setThreadId('second');
      state.setMessages([next]);
      state.setAllMessages([next, nextDraft]);
      state.setDrafts({ next: nextDraft });
    });
    expect(state.area.info()?.draft?.db_id).toBe('next-draft');
    expect(state.bottomOpen()).toBe(true);
    batch(() => {
      state.setThreadId('third');
      state.setDrafts({});
    });
    expect(state.bottomOpen()).toBe(false);
  });

  it('never opens a saved draft on touch, but keeps the reply row for it', () => {
    const state = setup(true);
    expect(state.mobileId()).toBeUndefined();
    expect(state.area.mobileMessage()?.db_id).toBe('parent');

    state.setDrafts({
      parent: { ...state.draft, updated_at: '2026-10-31T19:13:00.000Z' },
    });
    expect(state.mobileId()).toBeUndefined();
    batch(() => {
      state.setThreadId('second');
      state.setDrafts({});
    });
    state.setDrafts({ parent: state.draft });
    expect(state.mobileId()).toBeUndefined();
    expect(state.bottomOpen()).toBe(false);
  });

  it('closes an open touch composer when the thread changes', () => {
    const state = setup(true);
    state.openMobile('parent');
    expect(state.area.mobileMessage()).toBeUndefined();
    state.setThreadId('second');
    expect(state.mobileId()).toBeUndefined();
  });

  it('uses draft-only threads while respecting ownership and settlement gates', () => {
    const state = setup(false);
    state.setMessages([]);
    state.setAllMessages([state.draft]);
    expect(state.area.info()).toEqual({
      replyingTo: undefined,
      draft: state.draft,
    });
    expect(state.area.inFlow()).toBe(true);
    state.setOwner(false);
    expect(state.area.inFlow()).toBe(false);
    state.setOwner(true);
    state.setSettled(false);
    expect(state.area.inFlow()).toBe(false);
    state.setAllMessages([]);
    expect(state.area.info()).toBeUndefined();
  });

  it('never reports an in-flow reply input on touch', () => {
    const state = setup(true);
    state.setMessages([]);
    state.setAllMessages([state.draft]);
    expect(state.area.inFlow()).toBe(false);
  });
});
