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

const mail = (id: string, minute: number, name: string, isRead = true) =>
  message(id, {
    from: { email: `${name.toLowerCase()}@example.com`, name },
    created_at: at(minute),
    updated_at: at(minute),
    internal_date_ts: at(minute),
    body_html_sanitized: `<p>${id[0].toUpperCase()}${id.slice(1)} message.</p>`,
    is_read: isRead,
  });

const OPENED = [
  mail('first', 1, 'Ada'),
  mail('second', 2, 'Grace'),
  mail('third', 3, 'Alan'),
];
const [current, setCurrent] = createSignal(thread(OPENED));
window.deliverNewMail = () =>
  setCurrent(thread([...OPENED, mail('fourth', 4, 'Ada', false)]));

mountThreadFixture(current);
