import { createSignal } from 'solid-js';
import { message, thread } from '../../email-thread/tests/fixtures';
import { mountThreadFixture } from './thread-fixture';

declare global {
  interface Window {
    deliverNewMail: () => void;
  }
}

const at = (minute: number) =>
  `2026-09-01T10:${String(minute).padStart(2, '0')}:00Z`;

const mail = (index: number, isRead: boolean) => {
  const name = index % 2 === 0 ? 'Ada' : 'Grace';
  return message(`message-${index}`, {
    from: { email: `${name.toLowerCase()}@example.com`, name },
    created_at: at(index),
    updated_at: at(index),
    internal_date_ts: at(index),
    body_html_sanitized: `<p>Message ${index} of the thread.</p>`,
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

mountThreadFixture(current);
