/** What of a submit's answer is kept: a short error code, nothing else. */
import { expect, test } from 'bun:test';
import { errorCodeOf, tabSocketUrl } from '../submit.ts';

test('a top-level error or code that is a short code is kept', () => {
  expect(errorCodeOf('{"ok":false,"error":"captcha_failed"}')).toBe(
    'captcha_failed'
  );
  expect(errorCodeOf('{"code":"auth.captcha-invalid"}')).toBe(
    'auth.captcha-invalid'
  );
  // `error` first, when both are codes.
  expect(errorCodeOf('{"code":"e2","error":"e1"}')).toBe('e1');
});

test('anything else is dropped', () => {
  expect(errorCodeOf('{"error":"The captcha was wrong, try again"}')).toBe(
    undefined
  );
  expect(errorCodeOf('{"error":"CAPTCHA_FAILED"}')).toBe(undefined);
  expect(errorCodeOf(`{"error":"${'a'.repeat(65)}"}`)).toBe(undefined);
  expect(errorCodeOf('{"error":{"code":"nested"}}')).toBe(undefined);
  expect(errorCodeOf('{"message":"captcha_failed"}')).toBe(undefined);
  expect(errorCodeOf('["captcha_failed"]')).toBe(undefined);
  expect(errorCodeOf('"captcha_failed"')).toBe(undefined);
  expect(errorCodeOf('<html>captcha_failed</html>')).toBe(undefined);
  // A space is not a code's.
  expect(errorCodeOf('{"error":"bad code"}')).toBe(undefined);
});

test("a tab's DevTools socket is on the browser's host", () => {
  expect(tabSocketUrl('http://127.0.0.1:9333', 'ABC')).toBe(
    'ws://127.0.0.1:9333/devtools/page/ABC'
  );
  expect(tabSocketUrl('https://browser.example.invalid/', 'ABC')).toBe(
    'wss://browser.example.invalid/devtools/page/ABC'
  );
});
