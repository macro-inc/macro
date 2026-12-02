import { describe, expect, it } from 'vitest';
import { addBlocker, teamAgentRequest } from './agent-draft';

describe('team agent draft', () => {
  it('sends the trimmed name, with the role left to the agent', () => {
    expect(
      teamAgentRequest({
        name: '  Ada ',
        computerOnSale: true,
        purchaseKey: 'purchase-1',
        avatarUrl: null,
        role: '',
        personality: '',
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
        avatarUrl: null,
        role: '',
        personality: '',
      })
    ).toBe('name');
    expect(
      addBlocker({
        name: 'a'.repeat(65),
        computerOnSale: true,
        purchaseKey: 'purchase-1',
        avatarUrl: null,
        role: '',
        personality: '',
      })
    ).toBe('name_too_long');
    expect(
      addBlocker({
        name: 'Ada',
        computerOnSale: false,
        purchaseKey: 'purchase-1',
        avatarUrl: null,
        role: '',
        personality: '',
      })
    ).toBe('computer');
    expect(
      teamAgentRequest({
        name: 'Ada',
        computerOnSale: false,
        purchaseKey: 'p',
        avatarUrl: null,
        role: '',
        personality: '',
      })
    ).toBeUndefined();
  });

  it('sends the face, role and personality trimmed', () => {
    expect(
      teamAgentRequest({
        name: 'Ada',
        computerOnSale: true,
        purchaseKey: 'purchase-1',
        avatarUrl: 'https://static.macro.com/file/portrait-1',
        role: '  Triage support email \n',
        personality: ' Short and warm. ',
      })
    ).toEqual({
      name: 'Ada',
      jobDescription: 'Triage support email',
      personality: 'Short and warm.',
      avatarUrl: 'https://static.macro.com/file/portrait-1',
      purchaseKey: 'purchase-1',
    });
  });

  it('counts characters, not UTF-16 units, against the name limit', () => {
    expect(
      addBlocker({
        name: '🤖'.repeat(64),
        computerOnSale: true,
        purchaseKey: 'purchase-1',
        avatarUrl: null,
        role: '',
        personality: '',
      })
    ).toBeUndefined();
  });
});
