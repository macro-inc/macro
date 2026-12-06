import { expect, test } from 'bun:test';
import { domainOf, hasField, nameOf, onSite } from '../common.ts';

test("a site's own domain, name and links", () => {
  expect(domainOf('www.linear.app')).toBe('linear.app');
  expect(nameOf('app.example.com')).toBe('example');
  expect(
    onSite('https://auth.example.com/confirm?t=1', 'www.example.com')
  ).toBe(true);
  expect(onSite('https://example.com/confirm', 'www.example.com')).toBe(true);
  expect(onSite('https://evil-example.com/confirm', 'www.example.com')).toBe(
    false
  );
  expect(onSite('not a url', 'example.com')).toBe(false);
});

test('a field is found by its name, never its value', () => {
  const page = {
    url: 'https://a.test/',
    title: 'A',
    snapshot:
      '- textbox "Email" [ref=e1]: password@a.test\n- textbox "Confirm password" [ref=e2]',
  };
  expect(hasField(page, /password/i)).toBe(true);
  expect(
    hasField(
      { ...page, snapshot: '- textbox "Email" [ref=e1]: password@a.test' },
      /password/i
    )
  ).toBe(false);
});
