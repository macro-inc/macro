import { message, thread } from '../../email-thread/tests/fixtures';
import { mountThreadFixture } from './thread-fixture';

const paragraphs = (label: string) =>
  Array.from(
    { length: 40 },
    (_, index) => `<p>${label}, paragraph ${index + 1} of the update.</p>`
  ).join('');

const THREAD = thread([
  message('first', {
    from: { email: 'ada@example.com', name: 'Ada' },
    body_html_sanitized: paragraphs('First message'),
  }),
  message('second', {
    from: { email: 'grace@example.com', name: 'Grace' },
    body_html_sanitized: paragraphs('Second message'),
  }),
]);

mountThreadFixture(() => THREAD);
