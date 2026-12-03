import { createSignal } from 'solid-js';
import { message, thread } from '../../email-thread/tests/fixtures';
import { mountThreadFixture } from './thread-fixture';

declare global {
  interface Window {
    deliverNewMail: () => void;
    refreshThread: (markUnread?: string) => void;
  }
}

const at = (minute: number) =>
  `2026-09-01T10:${String(minute).padStart(2, '0')}:00Z`;

const mail = (index: number, isRead: boolean) => {
  const name = index % 2 === 0 ? 'Ada' : 'Grace';
  const body = `Message ${index} of the thread.`;
  return message(`message-${index}`, {
    from: { email: `${name.toLowerCase()}@example.com`, name },
    created_at: at(index),
    updated_at: at(index),
    internal_date_ts: at(index),
    // Message 6 is plain text, drawn as markdown; the rest are HTML.
    ...(index === 6
      ? { body_html_sanitized: null, body_text: body }
      : { body_html_sanitized: `<p>${body}</p>` }),
    is_read: isRead,
  });
};

// `?unread` opens the thread with its newest message still unread.
const unreadAtOpen = new URLSearchParams(location.search).has('unread');
const READ = [1, 2, 3, 4, 5, 6].map((index) =>
  mail(index, !(unreadAtOpen && index === 6))
);
const [current, setCurrent] = createSignal(thread(READ));
window.deliverNewMail = () => setCurrent(thread([...READ, mail(7, false)]));
// A refresh hands back a new object for every message, equal unless one is
// marked unread.
window.refreshThread = (markUnread) =>
  setCurrent(
    thread(
      current().messages.map((m) => ({
        ...structuredClone(m),
        is_read: m.db_id === markUnread ? false : m.is_read,
      }))
    )
  );

mountThreadFixture(current);
