import { describe, expect, it } from 'vitest';
import type { MethodInfo, PolicyEntry } from './model';
import {
  alreadyAllowedKinds,
  effectiveState,
  groupByKind,
  isApprover,
  isProposalApplied,
  labelInSentence,
  proposalEntity,
} from './permissions';

function method(
  key: string,
  entity: string,
  entityLabel: string,
  kind: MethodInfo['kind']
): MethodInfo {
  return { method: key, entity, entityLabel, kind, summary: `${key}.` };
}

function entry(
  target: PolicyEntry['target'],
  state: PolicyEntry['state']
): PolicyEntry {
  return { target, state, setBy: 'person', updatedAt: '2026-12-04T00:00:00Z' };
}

describe('groupByKind', () => {
  it('groups methods by kind in kind order, naming each entity once', () => {
    const groups = groupByKind([
      method('emails.send', 'email', 'Email', 'send'),
      method('crm.search', 'crm', 'CRM', 'read'),
      method('Contact.notes', 'contacts', 'Contacts', 'read'),
      method('crm.list', 'crm', 'CRM', 'read'),
    ]);
    expect(groups).toEqual([
      {
        kind: 'read',
        entities: [
          { entity: 'crm', label: 'CRM' },
          { entity: 'contacts', label: 'Contacts' },
        ],
      },
      { kind: 'send', entities: [{ entity: 'email', label: 'Email' }] },
    ]);
  });
});

describe('labelInSentence', () => {
  it('lowercases a plain label and keeps acronyms and names', () => {
    expect(labelInSentence('Tasks')).toBe('tasks');
    expect(labelInSentence('Contact profiles')).toBe('contact profiles');
    expect(labelInSentence('CRM')).toBe('CRM');
    expect(labelInSentence('GitHub')).toBe('GitHub');
  });
});

describe('effectiveState', () => {
  const entries = [
    entry({ kind: 'send' }, 'ask'),
    entry({ entity: 'channels', kind: 'send' }, 'deny'),
  ];

  it('takes the entity × kind entry, then the kind, then the default', () => {
    expect(effectiveState(entries, { entity: 'channels', kind: 'send' })).toBe(
      'deny'
    );
    expect(effectiveState(entries, { entity: 'email', kind: 'send' })).toBe(
      'ask'
    );
    expect(effectiveState(entries, { entity: 'email', kind: 'read' })).toBe(
      'allow'
    );
  });

  it('knows a method target only by its own entry', () => {
    expect(effectiveState(entries, { method: 'Task.rename' })).toBeUndefined();
  });
});

describe('isProposalApplied', () => {
  const proposed = [
    {
      target: { entity: 'tasks', kind: 'write' as const },
      proposed: 'allow' as const,
    },
    {
      target: { entity: 'tasks', kind: 'delete' as const },
      proposed: 'allow' as const,
    },
  ];

  it('is applied only when every proposed entry is saved as proposed', () => {
    expect(
      isProposalApplied(
        {
          entries: [
            entry({ entity: 'tasks', kind: 'write' }, 'allow'),
            entry({ entity: 'tasks', kind: 'delete' }, 'allow'),
          ],
        },
        proposed
      )
    ).toBe(true);
    expect(
      isProposalApplied(
        { entries: [entry({ entity: 'tasks', kind: 'write' }, 'allow')] },
        proposed
      )
    ).toBe(false);
    expect(isProposalApplied({ entries: [] }, [])).toBe(false);
  });
});

describe('alreadyAllowedKinds', () => {
  it('names the other kinds the policy allows on a one-entity proposal', () => {
    const policy = {
      entries: [entry({ entity: 'tasks', kind: 'send' }, 'deny')],
    };
    const proposed = [
      { target: { entity: 'tasks', kind: 'write' as const } },
      { target: { entity: 'tasks', kind: 'delete' as const } },
    ];
    expect(proposalEntity(proposed)).toBe('tasks');
    expect(alreadyAllowedKinds(policy, proposed)).toEqual(['read']);
  });

  it('says nothing about a proposal across entities', () => {
    const proposed = [
      { target: { entity: 'tasks', kind: 'write' as const } },
      { target: { kind: 'send' as const } },
    ];
    expect(proposalEntity(proposed)).toBeUndefined();
    expect(alreadyAllowedKinds({ entries: [] }, proposed)).toEqual([]);
  });
});

describe('isApprover', () => {
  it('matches the approver email against the viewer, with or without prefix', () => {
    expect(
      isApprover({
        approver: 'wolf@example.com',
        ownerId: 'macro|someone@example.com',
        userId: 'macro|wolf@example.com',
      })
    ).toBe(true);
    expect(
      isApprover({
        approver: 'wolf@example.com',
        ownerId: 'macro|wolf@example.com',
        userId: 'macro|julia@example.com',
      })
    ).toBe(false);
  });

  it('falls back to the session owner when the hold names nobody', () => {
    expect(
      isApprover({
        approver: undefined,
        ownerId: 'macro|wolf@example.com',
        userId: 'macro|wolf@example.com',
      })
    ).toBe(true);
    expect(
      isApprover({
        approver: null,
        ownerId: 'macro|wolf@example.com',
        userId: undefined,
      })
    ).toBe(false);
  });
});
