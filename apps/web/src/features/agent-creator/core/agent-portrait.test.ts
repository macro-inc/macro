import { describe, expect, it } from 'vitest';
import { randomLook } from './agent-portrait';

describe('agent portraits', () => {
  it('deals a colour over waves', () => {
    expect(randomLook(() => 0)).toEqual({
      colour: 'blue',
      background: 'waves',
    });
    expect(randomLook(() => 0.99)).toEqual({
      colour: 'slate',
      background: 'waves',
    });
  });
});
