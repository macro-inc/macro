import { describe, expect, it } from 'vitest';
import { message } from '../tests/messages';
import { formatShortDateTime } from './format-email-date';
import {
  carriesReadReceiptPixel,
  createReadReceiptOpenRecorder,
  latestReceiptPerThread,
  readReceiptDetail,
  readReceiptLabel,
  readReceiptPixelPrefixes,
  showsReadReceiptPixel,
  type ViewerInbox,
} from './read-receipt';

describe('recent receipt thread ordering', () => {
  it('keeps the newest event when pages overlap or arrive out of order', () => {
    const older = {
      id: 'a',
      threadId: 'thread-a',
      observedAt: '2026-12-01T12:00:00Z',
    };
    const newer = {
      id: 'c',
      threadId: 'thread-a',
      observedAt: '2026-12-01T13:00:00Z',
    };
    const other = {
      id: 'b',
      threadId: 'thread-b',
      observedAt: '2026-12-01T12:30:00Z',
    };
    expect(latestReceiptPerThread([older, other, newer, older])).toEqual([
      newer,
      other,
    ]);
    expect(latestReceiptPerThread([newer, other, older])).toEqual([
      newer,
      other,
    ]);
  });

  it('uses event identity to break timestamp ties without duplicating threads', () => {
    const first = {
      id: 'a',
      threadId: 'thread-a',
      observedAt: '2026-12-01T12:00:00Z',
    };
    const last = { ...first, id: 'c' };
    const other = { ...first, id: 'b', threadId: 'thread-b' };
    expect(latestReceiptPerThread([first, other, last])).toEqual([last, other]);
  });
});

const first = '2026-10-20T09:15:00Z';
const last = '2026-10-21T16:40:00Z';

const work: ViewerInbox = {
  id: 'work',
  email_address: 'Me@Work.example',
  sendAs: [{ email_address: 'team@work.example' }],
};
const personal: ViewerInbox = {
  id: 'personal',
  email_address: 'me@personal.example',
};
const delegated: ViewerInbox = {
  id: 'boss',
  email_address: 'boss@work.example',
  sendAs: null,
};
const inboxes = [work, personal, delegated];

describe('read receipt pixel visibility', () => {
  it('shows the pixel on a copy the viewer received from someone else', () => {
    const received = message('received', {
      link_id: 'personal',
      from: { email: 'alice@elsewhere.example' },
    });
    expect(showsReadReceiptPixel(received, inboxes)).toBe(true);
  });

  it.each([
    ['their primary address', 'me@work.example'],
    ['a send-as alias', 'TEAM@work.example'],
    ['an inbox they are a delegate of', 'boss@work.example'],
  ])('hides the pixel on a copy the viewer sent from %s', (_, from) => {
    const sent = message('sent', { link_id: 'work', from: { email: from } });
    expect(showsReadReceiptPixel(sent, inboxes)).toBe(false);
  });

  it('hides the pixel on a copy the sender also received', () => {
    const ccSelf = message('cc-self', {
      link_id: 'personal',
      from: { email: 'me@work.example' },
      cc: [{ email: 'me@personal.example' }],
    });
    expect(showsReadReceiptPixel(ccSelf, inboxes)).toBe(false);
  });

  it('hides the pixel on a Gmail sent copy from an unrecognised address', () => {
    const sent = message('sent', {
      link_id: 'boss',
      from: { email: 'unlisted-alias@work.example' },
      labels: [{ provider_label_id: 'SENT' }],
    });
    expect(showsReadReceiptPixel(sent, inboxes)).toBe(false);
  });

  it('hides the pixel on copies seen through sharing or before inboxes load', () => {
    const shared = message('shared', {
      link_id: 'someone-else',
      from: { email: 'alice@elsewhere.example' },
    });
    expect(showsReadReceiptPixel(shared, inboxes)).toBe(false);
    expect(showsReadReceiptPixel({ ...shared, link_id: 'personal' }, [])).toBe(
      false
    );
  });
});

describe('read receipts', () => {
  it('builds one pixel prefix per host without doubled slashes', () => {
    expect(
      readReceiptPixelPrefixes([
        'https://gateway.macro.com/email',
        'http://localhost:8087/',
      ])
    ).toEqual([
      'https://gateway.macro.com/email/opens/',
      'http://localhost:8087/opens/',
    ]);
  });

  it('labels unopened and opened messages', () => {
    expect(readReceiptLabel({ openCount: 0 })).toBe('No opens');
    expect(readReceiptLabel({ openCount: 1 })).toBe('1 open');
    expect(readReceiptDetail({ openCount: 0 })).toBe('No opens yet');
    expect(
      readReceiptLabel({
        openCount: 2,
        firstOpenedAt: first,
        lastOpenedAt: last,
      })
    ).toBe('2 opens');
  });

  it('describes a single open by its time', () => {
    expect(
      readReceiptDetail({
        openCount: 1,
        firstOpenedAt: last,
        lastOpenedAt: last,
      })
    ).toBe(`Opened ${formatShortDateTime(last)}`);
  });

  it('describes repeat opens with count, first and last times', () => {
    expect(
      readReceiptDetail({
        openCount: 3,
        firstOpenedAt: first,
        lastOpenedAt: last,
      })
    ).toBe(
      `3 opens · first ${formatShortDateTime(first)} · last ${formatShortDateTime(last)}`
    );
  });
});

describe('authenticated visible opens', () => {
  it('waits for foreground visibility, records once across refreshes, and records a new expansion', () => {
    const calls: string[] = [];
    const observe = createReadReceiptOpenRecorder((id) => calls.push(id));
    const received = {
      messageId: 'received',
      expanded: true,
      visible: false,
      present: true,
      eligible: true,
    };
    observe(received);
    observe({ ...received, visible: true, present: false });
    expect(calls).toEqual([]);
    observe({ ...received, visible: true });
    observe({ ...received, visible: true });
    observe(received);
    observe({ ...received, visible: true });
    expect(calls).toEqual(['received']);
    observe({ ...received, expanded: false });
    observe({ ...received, visible: true });
    expect(calls).toEqual(['received', 'received']);
  });

  it('does not attribute sender copies, unknown ownership, or collapsed messages', () => {
    const calls: string[] = [];
    const observe = createReadReceiptOpenRecorder((id) => calls.push(id));
    observe({
      messageId: 'sender',
      expanded: true,
      visible: true,
      present: true,
      eligible: false,
    });
    observe({
      messageId: 'received',
      expanded: false,
      visible: true,
      present: true,
      eligible: true,
    });
    expect(calls).toEqual([]);
    observe({
      messageId: 'received',
      expanded: true,
      visible: true,
      present: true,
      eligible: true,
    });
    observe({
      messageId: 'new-message',
      expanded: true,
      visible: true,
      present: true,
      eligible: true,
    });
    expect(calls).toEqual(['received', 'new-message']);
  });
});

it('skips untracked bodies before making an authenticated-open request', () => {
  const prefixes = readReceiptPixelPrefixes(['https://email.example.com']);
  expect(
    carriesReadReceiptPixel(
      { body_html_sanitized: '<p>Plain message</p>' },
      prefixes
    )
  ).toBe(false);
  expect(
    carriesReadReceiptPixel(
      {
        body_html_sanitized:
          '<img src="https://outside.example.com/opens/pixel">',
      },
      prefixes
    )
  ).toBe(false);
  expect(
    carriesReadReceiptPixel(
      {
        body_html_sanitized:
          '<img src="https://email.example.com/opens/pixel">',
      },
      prefixes
    )
  ).toBe(true);
});
