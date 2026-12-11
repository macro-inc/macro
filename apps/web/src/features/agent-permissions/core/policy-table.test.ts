import { describe, expect, it } from 'vitest';
import {
  applyUpdate,
  exceptionChoice,
  exceptionTarget,
  exceptionUpdate,
  filterEntityOptions,
  type PermissionCatalog,
  permissionTable,
  setDefaultUpdate,
  type TableEntry,
} from './policy-table';

const CATALOG: PermissionCatalog = {
  kinds: ['read', 'write', 'send', 'delete'],
  entities: [
    {
      entity: 'crm',
      label: 'Contacts & CRM',
      methods: [
        { method: 'crm.search', kind: 'read', summary: 'Search contacts.' },
        { method: 'Contact.rename', kind: 'write', summary: 'Rename.' },
      ],
    },
    {
      entity: 'tasks',
      label: 'Tasks',
      methods: [
        { method: 'tasks.list', kind: 'read', summary: 'List tasks.' },
        { method: 'tasks.create', kind: 'write', summary: 'Create a task.' },
        { method: 'Task.delete', kind: 'delete', summary: 'Delete it.' },
      ],
    },
    {
      entity: 'email',
      label: 'Email',
      methods: [
        { method: 'email.search', kind: 'read', summary: 'Search mail.' },
        { method: 'email.send', kind: 'send', summary: 'Send a message.' },
      ],
    },
  ],
};

function row(entries: TableEntry[], kind: string) {
  const found = permissionTable(CATALOG, entries).find(
    (candidate) => candidate.kind === kind
  );
  if (!found) throw new Error(`no ${kind} row`);
  return found;
}

describe('permissionTable', () => {
  it('shows the fallback default and no exceptions for an empty policy', () => {
    const table = permissionTable(CATALOG, []);
    expect(table.map((line) => [line.kind, line.defaultState])).toEqual([
      ['read', 'allow'],
      ['write', 'allow'],
      ['send', 'allow'],
      ['delete', 'allow'],
    ]);
    expect(table.every((line) => line.exceptions.length === 0)).toBe(true);
  });

  it('reads a kind entry as the default and entity entries as its exceptions', () => {
    const read = row(
      [
        { target: { kind: 'read' }, state: 'ask' },
        { target: { entity: 'crm', kind: 'read' }, state: 'deny' },
        // Another kind's exception isn't Read's.
        { target: { entity: 'tasks', kind: 'write' }, state: 'deny' },
      ],
      'read'
    );
    expect(read.defaultState).toBe('ask');
    expect(read.exceptions).toEqual([
      { type: 'entity', entity: 'crm', label: 'Contacts & CRM', state: 'deny' },
    ]);
    expect(read.options.map((option) => option.entity)).toEqual([
      'tasks',
      'email',
    ]);
    expect(read.followingDefault).toBe(2);
  });

  it('offers only entities that have methods of the kind', () => {
    expect(row([], 'send').options).toEqual([
      { entity: 'email', label: 'Email' },
    ]);
    expect(row([], 'delete').options).toEqual([
      { entity: 'tasks', label: 'Tasks' },
    ]);
  });

  it('lists a method entry under its kind with its entity and summary', () => {
    const write = row(
      [{ target: { method: 'tasks.create' }, state: 'deny' }],
      'write'
    );
    expect(write.exceptions).toEqual([
      {
        type: 'method',
        method: 'tasks.create',
        entity: 'tasks',
        label: 'Tasks',
        summary: 'Create a task.',
        state: 'deny',
      },
    ]);
    // A method exception doesn't take its entity out of the picker.
    expect(write.options.map((option) => option.entity)).toEqual([
      'crm',
      'tasks',
    ]);
  });

  it('leaves out entries naming entities or methods the catalog dropped', () => {
    const read = row(
      [
        { target: { entity: 'gone', kind: 'read' }, state: 'deny' },
        { target: { method: 'gone.read' }, state: 'deny' },
      ],
      'read'
    );
    expect(read.exceptions).toEqual([]);
  });
});

describe('exceptionChoice', () => {
  it('keeps a state other than the default', () => {
    expect(exceptionChoice('deny', 'allow')).toBe('deny');
    expect(exceptionChoice('allow', 'ask')).toBe('allow');
  });

  it('follows the default when the picked state is the default', () => {
    expect(exceptionChoice('ask', 'ask')).toBe('default');
  });
});

describe('state changes to entry updates', () => {
  it('sets a kind default', () => {
    expect(setDefaultUpdate('send', 'deny')).toEqual({
      set: [{ target: { kind: 'send' }, state: 'deny' }],
      clear: [],
    });
  });

  it('sets an entity exception, and clears it for "Use default"', () => {
    const target = exceptionTarget('read', {
      type: 'entity',
      entity: 'crm',
      label: 'Contacts & CRM',
      state: 'ask',
    });
    expect(exceptionUpdate(target, 'deny')).toEqual({
      set: [{ target: { entity: 'crm', kind: 'read' }, state: 'deny' }],
      clear: [],
    });
    expect(exceptionUpdate(target, 'default')).toEqual({
      set: [],
      clear: [{ entity: 'crm', kind: 'read' }],
    });
  });

  it('targets a method exception by its method', () => {
    expect(
      exceptionTarget('write', {
        type: 'method',
        method: 'tasks.create',
        entity: 'tasks',
        label: 'Tasks',
        summary: '',
        state: 'deny',
      })
    ).toEqual({ method: 'tasks.create' });
  });
});

describe('applyUpdate', () => {
  const plain = (entry: TableEntry) => entry;

  it('replaces an entry with the same target and clears named ones', () => {
    const entries: TableEntry[] = [
      { target: { kind: 'read' }, state: 'allow' },
      { target: { entity: 'crm', kind: 'read' }, state: 'ask' },
    ];
    const next = applyUpdate(
      entries,
      {
        set: [{ target: { kind: 'read' }, state: 'deny' }],
        clear: [{ entity: 'crm', kind: 'read' }],
      },
      plain
    );
    expect(next).toEqual([{ target: { kind: 'read' }, state: 'deny' }]);
    expect(row(next, 'read').exceptions).toEqual([]);
  });

  it('keeps an entity exception apart from its kind default', () => {
    const next = applyUpdate(
      [{ target: { kind: 'read' }, state: 'allow' }],
      setDefaultUpdate('write', 'ask'),
      plain
    );
    expect(next).toHaveLength(2);
    expect(row(next, 'write').defaultState).toBe('ask');
    expect(row(next, 'read').defaultState).toBe('allow');
  });
});

describe('filterEntityOptions', () => {
  it('matches labels and entity names, ignoring case', () => {
    const options = row([], 'read').options;
    expect(filterEntityOptions(options, 'CONTACT')).toEqual([
      { entity: 'crm', label: 'Contacts & CRM' },
    ]);
    expect(filterEntityOptions(options, 'tas')).toEqual([
      { entity: 'tasks', label: 'Tasks' },
    ]);
    expect(filterEntityOptions(options, '  ')).toHaveLength(3);
  });
});
