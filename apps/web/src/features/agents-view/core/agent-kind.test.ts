import { describe, expect, it } from 'vitest';
import { composerModeForAgent } from './agent-kind';

describe('composerModeForAgent', () => {
  it('keeps Auto for a chat agent', () => {
    expect(composerModeForAgent('auto', 'agent')).toBe('auto');
  });

  it('switches Auto and Chat to Code for a coding agent', () => {
    expect(composerModeForAgent('auto', 'coder')).toBe('code');
    expect(composerModeForAgent('chat', 'coder')).toBe('code');
  });

  it('switches Code to Chat for a chat agent', () => {
    expect(composerModeForAgent('code', 'agent')).toBe('chat');
  });

  it('keeps a mode that already shows the agent', () => {
    expect(composerModeForAgent('chat', 'agent')).toBe('chat');
    expect(composerModeForAgent('code', 'coder')).toBe('code');
  });
});
