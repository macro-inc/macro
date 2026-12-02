import { describe, expect, it } from 'vitest';
import {
  agentDraftComplete,
  agentSaveParams,
  autoAcceptsPermissions,
  type ConnectedHarness,
  harnessCodes,
  IN_MEMORY_HARNESS,
  preferredModelIdFor,
  slugAgentTag,
} from './agent-draft';

const MACHINE: ConnectedHarness = {
  id: 'machine-1',
  name: 'Mac',
  kind: 'macrod',
  allowPermissionBypass: true,
  target: { harness: 'macrod', harnessId: 'machine-1' },
};

describe('slugAgentTag', () => {
  it('turns a name into a mentionable tag', () => {
    expect(slugAgentTag('Release Writer')).toBe('release-writer');
    expect(slugAgentTag('@Bug  Fixer!')).toBe('bug-fixer');
    expect(slugAgentTag('  ')).toBe('');
  });
});

describe('preferredModelIdFor', () => {
  it('is empty until the catalog is known', () => {
    expect(preferredModelIdFor(undefined)).toBe('');
  });

  it('keeps the runtime default when selection is unsupported', () => {
    expect(preferredModelIdFor({ status: 'unsupported', models: [] })).toBe(
      'default'
    );
  });

  it('prefers the current model, else the first listed', () => {
    const models = [
      { id: 'small', name: 'Small' },
      { id: 'large', name: 'Large' },
    ];
    expect(
      preferredModelIdFor({
        status: 'available',
        models,
        currentModel: 'large',
      })
    ).toBe('large');
    expect(
      preferredModelIdFor({ status: 'available', models, currentModel: 'gone' })
    ).toBe('small');
  });
});

describe('runtime defaults', () => {
  it('chats and auto-accepts in Macro, codes and asks on a machine', () => {
    expect(harnessCodes(IN_MEMORY_HARNESS)).toBe(false);
    expect(autoAcceptsPermissions(IN_MEMORY_HARNESS, false)).toBe(true);
    expect(harnessCodes(MACHINE)).toBe(true);
    expect(autoAcceptsPermissions(MACHINE, false)).toBe(false);
    expect(autoAcceptsPermissions(MACHINE, true)).toBe(true);
    expect(
      autoAcceptsPermissions({ ...MACHINE, allowPermissionBypass: false }, true)
    ).toBe(false);
  });
});

describe('agentDraftComplete', () => {
  const complete = {
    name: 'Scout',
    tag: 'scout',
    harness: IN_MEMORY_HARNESS,
    defaultModel: 'small',
    channelMode: 'all' as const,
    channelIds: [],
    mcp: { scope: 'owner_connections' as const },
    shareAllowed: true,
  };

  it('accepts a named agent with a runtime and a model', () => {
    expect(agentDraftComplete(complete)).toBe(true);
  });

  it('rejects a draft missing any required part', () => {
    expect(agentDraftComplete({ ...complete, name: ' ' })).toBe(false);
    expect(agentDraftComplete({ ...complete, tag: '' })).toBe(false);
    expect(agentDraftComplete({ ...complete, harness: undefined })).toBe(false);
    expect(agentDraftComplete({ ...complete, defaultModel: '' })).toBe(false);
    expect(agentDraftComplete({ ...complete, channelMode: 'selected' })).toBe(
      false
    );
    expect(
      agentDraftComplete({
        ...complete,
        mcp: { scope: 'selected', servers: [] },
      })
    ).toBe(false);
    expect(agentDraftComplete({ ...complete, shareAllowed: false })).toBe(
      false
    );
  });
});

describe('agentSaveParams', () => {
  it('sends a machine as the macrod slug plus its id', () => {
    const params = agentSaveParams({
      name: ' Coder ',
      tag: 'Coder',
      instructions: ' Fix bugs. ',
      harness: MACHINE,
      defaultModel: 'default',
      channelMode: 'all',
      channelIds: ['ignored'],
      mcp: { scope: 'owner_connections' },
      teamId: 'team-1',
      autoAcceptPermissions: false,
      isCoding: true,
    });

    expect(params).toEqual({
      avatarUrl: undefined,
      channelIds: [],
      channelScope: 'all',
      defaultModel: 'default',
      handle: 'coder',
      harness: 'macrod',
      harnessId: 'machine-1',
      name: 'Coder',
      instructions: 'Fix bugs.',
      mcp: { scope: 'owner_connections' },
      teamId: 'team-1',
      autoAcceptPermissions: false,
      isCoding: true,
    });
  });
});
