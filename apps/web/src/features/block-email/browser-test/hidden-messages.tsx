// A six-message thread, whose middle three messages fold into the
// "Show 3 hidden messages" row; no network.
import { message, thread } from '../../email-thread/tests/fixtures';
import { mountThreadFixture } from './thread-fixture';

const at = (minute: number) =>
  `2026-09-01T10:${String(minute).padStart(2, '0')}:00Z`;

const THREAD = thread(
  ['first', 'second', 'third', 'fourth', 'fifth', 'sixth'].map((id, index) =>
    message(id, {
      from: { email: 'ada@example.com', name: 'Ada' },
      created_at: at(index + 1),
      updated_at: at(index + 1),
      internal_date_ts: at(index + 1),
      body_html_sanitized: `<p>Message ${index + 1}.</p>`,
    })
  )
);

mountThreadFixture(() => THREAD);
