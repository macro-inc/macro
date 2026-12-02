import { describe, expect, it } from 'vitest';
import { addBlocker, teamAgentRequest } from './team-agent-draft';

describe('team agent draft', () => {
  it('sends the trimmed name, with the role left to the agent', () => {
    expect(
      teamAgentRequest({
        name: '  Ada ',
        computerOnSale: true,
        purchaseKey: 'purchase-1',
      })
    ).toEqual({
      name: 'Ada',
      jobDescription: '',
      personality: '',
      avatarUrl: null,
      purchaseKey: 'purchase-1',
    });
  });

  it('asks for a name first, then a shorter one, then a computer on sale', () => {
    expect(
      addBlocker({
        name: '  ',
        computerOnSale: false,
        purchaseKey: 'purchase-1',
      })
    ).toBe('name');
    expect(
      addBlocker({
        name: 'a'.repeat(65),
        computerOnSale: true,
        purchaseKey: 'purchase-1',
      })
    ).toBe('name_too_long');
    expect(
      addBlocker({
        name: 'Ada',
        computerOnSale: false,
        purchaseKey: 'purchase-1',
      })
    ).toBe('computer');
    expect(
      teamAgentRequest({ name: 'Ada', computerOnSale: false, purchaseKey: 'p' })
    ).toBeUndefined();
  });

  it('counts characters, not UTF-16 units, against the name limit', () => {
    expect(
      addBlocker({
        name: '🤖'.repeat(64),
        computerOnSale: true,
        purchaseKey: 'purchase-1',
      })
    ).toBeUndefined();
  });
});
