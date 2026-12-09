import { TOKENS } from '@core/hotkey/tokens';
import { describe, expect, it } from 'vitest';
import { destinationTakesKeyboard } from './destination-takes-keyboard';

describe('destinationTakesKeyboard', () => {
  it('lets a search keep the keyboard in the Search it runs in', () => {
    expect(destinationTakesKeyboard({ kind: 'search' })).toBe(true);
  });

  it('lets Go to Search keep the keyboard in the Search it brings forward', () => {
    expect(
      destinationTakesKeyboard({
        kind: 'command',
        data: { hotkeyToken: TOKENS.sidebar.goTo.search },
      })
    ).toBe(true);
  });

  it('returns the keyboard after other commands and results', () => {
    expect(
      destinationTakesKeyboard({
        kind: 'command',
        data: { hotkeyToken: TOKENS.sidebar.goTo.mail },
      })
    ).toBe(false);
    expect(destinationTakesKeyboard({ kind: 'command', data: {} })).toBe(false);
    expect(destinationTakesKeyboard({ kind: 'entity' })).toBe(false);
  });
});
