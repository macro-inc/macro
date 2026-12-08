import { afterEach, expect, it } from 'vitest';
import {
  bufferCreateMenuSearchKey,
  clearPendingCreateMenuSearch,
  takePendingCreateMenuSearch,
} from './pending-create-menu-search';

afterEach(clearPendingCreateMenuSearch);

it('preserves case and Backspace edits until the input takes the text', () => {
  for (const key of ['e', 'g', 'Backspace', 'G', ' ', '?']) {
    bufferCreateMenuSearchKey(key);
  }
  expect(takePendingCreateMenuSearch()).toBe('eG ?');
  expect(takePendingCreateMenuSearch()).toBe('');
});

it('discards a closed opening before collecting the next opening', () => {
  bufferCreateMenuSearchKey('d');
  clearPendingCreateMenuSearch();
  bufferCreateMenuSearchKey('e');
  expect(takePendingCreateMenuSearch()).toBe('e');
});

it('leaves menu commands out of the text and tolerates Backspace on empty', () => {
  for (const key of [
    'Backspace',
    '/',
    'Enter',
    'Escape',
    'ArrowDown',
    'Shift',
  ]) {
    bufferCreateMenuSearchKey(key);
  }
  expect(takePendingCreateMenuSearch()).toBe('');
  bufferCreateMenuSearchKey('t');
  bufferCreateMenuSearchKey('Backspace');
  bufferCreateMenuSearchKey('Backspace');
  expect(takePendingCreateMenuSearch()).toBe('');
});
