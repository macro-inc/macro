import { useMessageRootsQuery } from '@queries/messages/document-messages';
import type { Message, MessageListItem } from '@service-storage/messages';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  useVideoCommentSource,
  videoAnchor,
  videoThread,
} from './video-comments';

// These mapping tests do not mount the live comment query/mutation hooks.
vi.mock('@queries/messages/document-messages', () => ({
  useMessageRootsQuery: vi.fn(),
}));
vi.mock('@queries/messages/mutations', () => ({
  usePatchThreadMutation: vi.fn(),
}));

type Anchor = MessageListItem['state']['anchor'];

const parent = { type: 'document' as const, id: 'video' };
const region = { x: 0.1, y: 0.2, width: 0.3, height: 0.4 };
const anchor: Anchor = { type: 'video', timeMs: 42_500, region };

const message = (id: string, sender: string, content: string): Message => ({
  id,
  parent,
  sender_id: sender,
  content,
  mentions: [],
  attachments: [],
  reactions: [],
  created_at: '2026-10-05T12:00:00.000Z',
  updated_at: '2026-10-05T12:00:00.000Z',
});

const root = (
  overrides: Partial<MessageListItem> = {},
  state: Partial<MessageListItem['state']> = {}
): MessageListItem => ({
  ...message('root', 'u1', 'Trim   this\nshot'),
  state: {
    root_id: 'root',
    user_id: 'u1',
    resolved: false,
    anchor,
    created_at: '',
    updated_at: '',
    ...state,
  },
  thread: { reply_count: 0, preview: [], latest_reply_at: null },
  ...overrides,
});

const name = (id: string) => (id === 'u1' ? 'Alex' : 'Blair');

describe('video comment threads', () => {
  it('reads a moment with its region', () => {
    expect(videoAnchor(anchor)).toEqual({ timeMs: 42_500, region });
    expect(videoAnchor({ type: 'video', timeMs: 0 })).toEqual({
      timeMs: 0,
      region: null,
    });
    expect(videoAnchor(null)).toBeNull();
  });

  it('summarizes a thread at a moment', () => {
    expect(
      videoThread(
        root({
          thread: { reply_count: 2, preview: [], latest_reply_at: null },
        }),
        name
      )
    ).toEqual({
      id: 'root',
      anchor: { timeMs: 42_500, region },
      resolved: false,
      author: { id: 'u1', name: 'Alex' },
      text: 'Trim this shot',
      createdAt: Date.parse('2026-10-05T12:00:00.000Z'),
      replyCount: 2,
    });
  });

  it('reads a root with no anchor as a comment on the whole video', () => {
    expect(videoThread(root({}, { anchor: null }), name)?.anchor).toBeNull();
  });

  it('leaves out roots anchored some other way', () => {
    const fig: Anchor = { type: 'fig', pageId: '0:1', x: 1, y: 2 };

    expect(videoThread(root({}, { anchor: fig }), name)).toBeUndefined();
  });

  it('leaves out deleted threads but keeps a deleted root with replies', () => {
    const deletedAt = '2026-10-06T12:00:00.000Z';
    const replied = { reply_count: 1, preview: [], latest_reply_at: null };

    expect(
      videoThread(root({}, { deleted_at: deletedAt }), name)
    ).toBeUndefined();
    expect(videoThread(root({ deleted_at: deletedAt }), name)).toBeUndefined();
    expect(
      videoThread(root({ deleted_at: deletedAt, thread: replied }), name)?.text
    ).toBe('');
  });
});

/** The source over a roots query in a given state. */
function sourceOver(state: {
  data: MessageListItem[];
  hasData: boolean;
  isPending: boolean;
  isError: boolean;
}) {
  vi.mocked(useMessageRootsQuery).mockReturnValue({
    ...state,
    isSuccess: !state.isPending && !state.isError,
    refetch: vi.fn(),
  });

  return createRoot((dispose) => {
    const source = useVideoCommentSource({
      documentId: () => 'video',
      displayName: name,
    });
    const read = {
      loaded: source.loaded(),
      loading: source.loading(),
      failed: source.failed(),
      threads: source.threads().length,
    };
    dispose();
    return read;
  });
}

describe('video comment source', () => {
  it('fails when the comments never loaded', () => {
    expect(
      sourceOver({ data: [], hasData: false, isPending: false, isError: true })
    ).toEqual({ loaded: false, loading: false, failed: true, threads: 0 });
  });

  it('keeps an empty list through a failed refetch', () => {
    expect(
      sourceOver({ data: [], hasData: true, isPending: false, isError: true })
    ).toEqual({ loaded: true, loading: false, failed: false, threads: 0 });
  });

  it('keeps loaded comments through a failed refetch', () => {
    expect(
      sourceOver({
        data: [root()],
        hasData: true,
        isPending: false,
        isError: true,
      })
    ).toEqual({ loaded: true, loading: false, failed: false, threads: 1 });
  });
});
