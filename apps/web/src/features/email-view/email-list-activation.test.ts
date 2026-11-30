import { describe, expect, it } from 'vitest';
import { emailListHandlesKeyEvent } from './email-list-activation';

function enterOn(target: Element) {
  const event = new KeyboardEvent('keydown', { key: 'Enter' });
  Object.defineProperty(event, 'target', { value: target });
  return event;
}

describe('emailListHandlesKeyEvent', () => {
  it('opens the focused thread from the list itself', () => {
    const grid = document.createElement('div');
    grid.setAttribute('role', 'grid');
    expect(emailListHandlesKeyEvent(enterOn(grid))).toBe(true);
    expect(emailListHandlesKeyEvent(undefined)).toBe(true);
  });

  it('opens the focused thread from a row checkbox a click left focused', () => {
    const checkbox = document.createElement('button');
    checkbox.setAttribute('role', 'checkbox');
    expect(emailListHandlesKeyEvent(enterOn(checkbox))).toBe(true);
  });

  it.each([
    ['a header button', 'button', { 'aria-label': 'Filter email' }],
    ['a row action', 'button', { 'aria-label': 'Archive email' }],
    ['a reminder action', 'button', { 'data-reminder-action': '' }],
    ['a link', 'a', { href: '#/mail/new' }],
  ])('leaves Enter to %s', (_, tag, attributes) => {
    const control = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) {
      control.setAttribute(name, value);
    }
    const icon = document.createElement('span');
    control.append(icon);
    expect(emailListHandlesKeyEvent(enterOn(control))).toBe(false);
    expect(emailListHandlesKeyEvent(enterOn(icon))).toBe(false);
  });
});
