import { describe, expect, it } from 'vitest';
import type { MethodInfo } from '../core/model';
import {
  actionSegments,
  joinSegments,
  markedSegments,
  methodsTitle,
  proposalQuestion,
  targetAction,
  targetEntity,
  targetMethod,
} from './wording';

const READ_CRM: MethodInfo = {
  method: 'crm.search',
  entity: 'crm',
  entityLabel: 'CRM',
  kind: 'read',
  summary: 'Searches companies and people.',
};
const READ_CONTACTS: MethodInfo = {
  method: 'Contact.notes',
  entity: 'contacts',
  entityLabel: 'Contact profiles',
  kind: 'read',
  summary: 'Reads a contact’s notes.',
};
const SEND_EMAIL: MethodInfo = {
  method: 'emails.send',
  entity: 'email',
  entityLabel: 'Email',
  kind: 'send',
  summary: 'Sends an email.',
};

const highlighted = (segments: { text: string; highlight?: boolean }[]) =>
  segments
    .filter((segment) => segment.highlight)
    .map((segment) => segment.text);

describe('markedSegments', () => {
  it('splits marked words into highlighted segments', () => {
    expect(markedSegments('a <h>b</h> c<h>d</h>')).toEqual([
      { text: 'a ' },
      { text: 'b', highlight: true },
      { text: ' c' },
      { text: 'd', highlight: true },
    ]);
  });
});

describe('joinSegments', () => {
  it('keeps each item’s segments whole between the list’s separators', () => {
    const joined = joinSegments([
      [{ text: 'x', highlight: true }],
      [{ text: 'y', highlight: true }],
      [{ text: 'z', highlight: true }],
    ]);
    expect(highlighted(joined)).toEqual(['x', 'y', 'z']);
    expect(joined.filter((segment) => !segment.highlight)).toHaveLength(2);
  });
});

describe('actionSegments', () => {
  it('highlights one verb per kind and every entity, each once', () => {
    const segments = actionSegments(
      [READ_CRM, READ_CONTACTS, SEND_EMAIL, READ_CRM],
      'your'
    );
    const words = highlighted(segments);
    // Two kinds → two verbs, plus three distinct entities in sentence case.
    expect(words).toHaveLength(5);
    expect(words).toEqual(
      expect.arrayContaining(['CRM', 'contact profiles', 'email'])
    );
  });
});

describe('methodsTitle', () => {
  it('uses a lone method’s summary without its period', () => {
    expect(methodsTitle([SEND_EMAIL])).toBe('Sends an email');
  });

  it('names the entities of several methods', () => {
    const title = methodsTitle([READ_CRM, SEND_EMAIL]);
    expect(title).toContain('CRM');
    expect(title).toContain('email');
  });
});

describe('proposalQuestion', () => {
  it('names an entity every proposed kind shares once, after the verbs', () => {
    const segments = proposalQuestion('Macro', [
      { target: { entity: 'tasks', kind: 'write' }, proposed: 'allow' },
      { target: { entity: 'tasks', kind: 'delete' }, proposed: 'allow' },
    ]);
    const words = highlighted(segments);
    expect(words.filter((word) => word === 'tasks')).toHaveLength(1);
    expect(words).toHaveLength(3);
    expect(words.at(-1)).toBe('tasks');
  });

  it('gives each kind its own things when they differ', () => {
    const words = highlighted(
      proposalQuestion('Macro', [
        { target: { entity: 'tasks', kind: 'write' }, proposed: 'allow' },
        { target: { entity: 'channels', kind: 'send' }, proposed: 'allow' },
      ])
    );
    expect(words).toHaveLength(4);
    expect(words).toEqual(expect.arrayContaining(['tasks', 'channels']));
  });

  it('highlights a single method by its key', () => {
    const words = highlighted(
      proposalQuestion('Macro', [
        { target: { method: 'Task.rename' }, proposed: 'allow' },
      ])
    );
    expect(words).toEqual(['Task.rename']);
  });

  it('asks plainly, without highlights, when a change is not an allow', () => {
    const segments = proposalQuestion('Macro', [
      { target: { kind: 'send' }, proposed: 'ask' },
    ]);
    expect(highlighted(segments)).toEqual([]);
    expect(segments).toHaveLength(1);
  });
});

describe('single-method rows', () => {
  const target = { method: 'Task.delete' };
  const label = { entityLabel: 'Tasks', kind: 'delete' as const };

  it('name the entity and action from the catalog, with the key as detail', () => {
    expect(targetEntity(target, undefined, label)).toBe('Tasks');
    expect(targetAction(target, label)).toBe('Delete');
    expect(targetMethod(target, label)).toBe('Task.delete');
  });

  it('fall back to the key before the catalog loads', () => {
    expect(targetEntity(target)).toBe('Task.delete');
    expect(targetAction(target)).toBe('');
    expect(targetMethod(target)).toBeUndefined();
  });
});
