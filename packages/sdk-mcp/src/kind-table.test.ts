import { beforeAll, describe, expect, test } from 'vitest';
import {
  buildKindTable,
  entityLabel,
  inheritedSummary,
  type KindTableReview,
  kindTableSnapshot,
  kindText,
  summaryOf,
} from '../scripts/kind-table';
import { catalog } from './generated/catalog';
import type { CallMember, Kind, KindTable, PropMember } from './kind-table';

let table: KindTable;
let review: KindTableReview;

beforeAll(() => {
  ({ table, review } = buildKindTable('test'));
}, 120_000);

function member(key: string) {
  const dot = key.lastIndexOf('.');
  const receiver = table.receivers[key.slice(0, dot)];
  return receiver?.members[key.slice(dot + 1)];
}

function call(key: string): CallMember['call'] {
  const found = member(key);
  if (!found || found === 'hidden' || !('call' in found))
    throw new Error(`${key} is not a call`);
  return found.call;
}

function prop(key: string): PropMember['prop'] {
  const found = member(key);
  if (!found || found === 'hidden' || !('prop' in found))
    throw new Error(`${key} is not a prop`);
  return found.prop;
}

/** Every receiver name a kind refers to, and every shape name. */
function references(
  kind: Kind,
  into: { receivers: string[]; shapes: string[] }
) {
  if (typeof kind === 'string') return into;
  if ('object' in kind) into.receivers.push(...kind.object);
  else if ('shape' in kind) into.shapes.push(kind.shape);
  else if ('list' in kind) references(kind.list, into);
  else if ('promise' in kind) references(kind.promise, into);
  else if ('stream' in kind) references(kind.stream, into);
  else if ('tuple' in kind)
    for (const item of kind.tuple) references(item, into);
  else if ('oneOf' in kind)
    for (const item of kind.oneOf) references(item, into);
  else for (const item of Object.values(kind.record)) references(item, into);
  return into;
}

describe('the SDK kind table', () => {
  test('matches its review snapshot', async () => {
    await expect(kindTableSnapshot(table, review)).toMatchFileSnapshot(
      './__snapshots__/kinds.snapshot.json'
    );
  });

  test('lists inherited members under every class that exposes them', () => {
    expect(call('Document.rename')).toMatchObject({
      request: true,
      hint: 'write',
    });
    expect(call('Document.rename').declaredIn).toBeUndefined();
    expect(call('Task.rename')).toMatchObject({
      request: true,
      hint: 'write',
      declaredIn: 'Document',
    });
    expect(call('Spreadsheet.rename').declaredIn).toBe('Document');
    expect(table.receivers.Task).toMatchObject({
      class: 'Task',
      extends: 'Document',
      entity: 'tasks',
    });
    expect(table.receivers.Document?.entity).toBe('documents');
    // Abstract bases' members land on each concrete class.
    expect(call('Project.favorite').declaredIn).toBe('FavoritableEntity');

    // Every member a class's SDK ancestor receiver has, it has too.
    for (const [key, receiver] of Object.entries(table.receivers)) {
      for (
        let parent = receiver.extends;
        parent;
        parent = table.receivers[parent]?.extends
      ) {
        const ancestor = table.receivers[parent];
        if (!ancestor) continue;
        for (const name of Object.keys(ancestor.members))
          expect(
            receiver.members[name],
            `${key}.${name} (from ${parent})`
          ).toBeDefined();
      }
    }
  });

  test('an inherited summary names the class exposing it', () => {
    expect(call('Document.rename').summary).toBe('Rename the document.');
    expect(call('Task.rename').summary).toBe('Rename the task.');
    expect(call('Task.delete').summary).toBe('Delete the task.');
    expect(call('Task.restore').summary).toBe('Restore a soft-deleted task.');
    expect(call('Spreadsheet.rename').summary).toBe('Rename the spreadsheet.');
    expect(call('Task.favorite').summary).toBe(
      "Add this task to the user's favorites."
    );
  });

  test('reads `this` as the receiver exposing the member', () => {
    expect(call('Task.favorite').returns).toEqual({
      promise: { object: ['Task'] },
    });
    expect(call('Document.favorite').returns).toEqual({
      promise: { object: ['Document'] },
    });
  });

  test('lazy detail fields are reads that make a request', () => {
    expect(call('Document.name')).toEqual(
      expect.objectContaining({
        lazy: true,
        request: true,
        hint: 'read',
        returns: { promise: 'data' },
      })
    );
    expect(call('Task.name')).toMatchObject({
      lazy: true,
      declaredIn: 'Document',
    });
    const unhinted = Object.entries(table.receivers).flatMap(
      ([key, receiver]) =>
        Object.entries(receiver.members)
          .filter(
            ([, value]) =>
              value !== 'hidden' &&
              'call' in value &&
              value.call.lazy &&
              !value.call.hint
          )
          .map(([name]) => `${key}.${name}`)
    );
    expect(unhinted).toEqual([]);
    // An object literal's arrow is a plain call, not a lazy field.
    expect(call('CodeExecution.reviews.create')).toMatchObject({
      request: true,
      hint: 'write',
      returns: { promise: { object: ['SessionReview'] } },
    });
    expect(call('CodeExecution.reviews.create').lazy).toBeUndefined();
  });

  test('describes what each member returns', () => {
    expect(call('tasks.create').returns).toEqual({
      promise: { object: ['Task'] },
    });
    expect(call('tasks.search').returns).toEqual({
      stream: { object: ['Task'] },
    });
    expect(call('tasks.findSimilar').returns).toEqual({
      promise: { list: { shape: 'SimilarTask' } },
    });
    expect(table.types.SimilarTask).toEqual({
      record: { task: { object: ['Task'] } },
    });
    expect(table.types.Task).toEqual({ object: ['Task'] });
    expect(table.types.Macro).toEqual({ object: ['macro'] });
    // Bytes and SDK objects in a Map are opaque.
    expect(call('images.download').returns).toEqual({ promise: 'opaque' });
    expect(call('users.profilePictures').returns).toEqual({
      promise: 'opaque',
    });
    expect(prop('Task.id').kind).toBe('data');
  });

  test('selectors and handle builders make no request', () => {
    expect(call('tasks.byId')).toMatchObject({
      returns: { object: ['Task'] },
      request: false,
    });
    expect(call('tasks.byId').hint).toBeUndefined();
    expect(call('Thread.channel')).toMatchObject({
      returns: { object: ['Channel'] },
      request: false,
    });
    expect(call('Task.webUrl')).toMatchObject({
      returns: 'data',
      request: false,
    });
    // A free member never hands back a promise or a stream, and every
    // request-making member has a hint.
    const wrong: string[] = [];
    for (const [key, receiver] of Object.entries(table.receivers))
      for (const [name, value] of Object.entries(receiver.members)) {
        if (value === 'hidden') continue;
        const kind = 'call' in value ? value.call.returns : value.prop.kind;
        const request = Boolean(
          'call' in value ? value.call.request : value.prop.request
        );
        const hint = 'call' in value ? value.call.hint : value.prop.hint;
        const awaits =
          typeof kind === 'object' && ('promise' in kind || 'stream' in kind);
        if (awaits !== request || (request && !hint))
          wrong.push(`${key}.${name}`);
      }
    expect(wrong).toEqual([]);
  });

  test('names a sub-object per owner', () => {
    expect(prop('Task.access').kind).toEqual({ object: ['Task.access'] });
    expect(call('Task.access.grant')).toMatchObject({
      request: true,
      hint: 'delete',
    });
    expect(table.receivers['Task.access']?.entity).toBe('tasks');
    expect(call('Task.canvas')).toMatchObject({
      returns: { object: ['Task.canvas'] },
      request: false,
    });
    // A back-reference to the owner is the owner.
    expect(prop('Task.canvas.document').kind).toEqual({ object: ['Task'] });
    expect(prop('Document.canvas.document').kind).toEqual({
      object: ['Document'],
    });
  });

  test('narrows a class with subclasses only where the code builds exactly it', () => {
    expect(call('documents.byId').returns).toEqual({
      object: ['Document'],
    });
    expect(call('documents.createSpreadsheet').returns).toEqual({
      promise: { object: ['Spreadsheet'] },
    });
    // Built where the table can't follow: every class it may be, each
    // subclass of Document included.
    expect(prop('DocumentAnchor.document').kind).toEqual({
      object: ['Artifact', 'Document', 'Spreadsheet', 'Task'],
    });
  });

  test('names option types whose fields hold handles, joinable field by field', () => {
    // A program annotates `const routine: RoutineOptions = { … }`; each
    // variant lists every field some variant holds a handle in, so the
    // loader's join is exact, and a field a variant declares `never` is absent.
    const options = table.types.RoutineOptions;
    if (!options || typeof options !== 'object' || !('oneOf' in options))
      throw new Error('RoutineOptions is a union of records');
    const fields = options.oneOf.map((variant) =>
      typeof variant === 'object' && 'record' in variant
        ? Object.keys(variant.record).sort()
        : []
    );
    expect(fields).toEqual([
      ['agent', 'trigger'],
      ['steps', 'subRoutines', 'trigger'],
    ]);
    expect(kindText(table.types.RoutineEventFilter ?? 'data')).toContain(
      'entities:list(shape(EntityReference))'
    );
    // A union of plain objects that are all data is data.
    expect(table.types.RoutineTrigger).toBeUndefined();
  });

  test('every name in types is a name the SDK root exports', () => {
    // buildKindTable throws otherwise; the table built above passed.
    expect(Object.keys(table.types)).toContain('SimilarTask');
    expect(Object.keys(table.types)).toContain('RoutineOptions');
  });

  test('a getter that awaits is a prop that makes a request', () => {
    expect(prop('PropertyDefinition.displayName')).toMatchObject({
      kind: { promise: 'data' },
      request: true,
      hint: 'read',
    });
  });

  test('hides what a program must not touch', () => {
    for (const key of [
      'macro._client',
      'macro.events',
      'macro.requestedAs',
      'Task.client',
      'Task.detail',
      'Task.fetch',
      'Task.toJSON',
      'Task.constructor',
      'Task.byId',
    ])
      expect(member(key), key).toBe('hidden');
    expect(table.receivers.events).toBeUndefined();
  });

  test('holds together the way the analyzer loads it', () => {
    const banned = new Set([
      'then',
      'constructor',
      'prototype',
      '__proto__',
      '__defineGetter__',
      '__defineSetter__',
      '__lookupGetter__',
      '__lookupSetter__',
      'hasOwnProperty',
      'isPrototypeOf',
      'propertyIsEnumerable',
      'toLocaleString',
      'toString',
      'valueOf',
    ]);
    const named = { receivers: [] as string[], shapes: [] as string[] };
    for (const kind of [
      ...Object.values(table.context),
      ...Object.values(table.types),
    ])
      references(kind, named);
    for (const [key, receiver] of Object.entries(table.receivers))
      for (const [name, value] of Object.entries(receiver.members)) {
        if (value === 'hidden') continue;
        expect(banned.has(name), `${key}.${name} is usable`).toBe(false);
        references(
          'call' in value ? value.call.returns : value.prop.kind,
          named
        );
      }
    for (const receiver of named.receivers)
      expect(table.receivers[receiver], receiver).toBeDefined();
    for (const shape of named.shapes)
      expect(table.types[shape], shape).toBeDefined();
    for (const image of table.images)
      expect(table.receivers[image]?.members.toJSON, image).toBe('hidden');
    expect(table.context).toEqual({
      macro: { object: ['macro'] },
      session: { object: ['AgentSession'] },
      execution: { object: ['CodeExecution'] },
    });
    expect(table.errorFields).toEqual(
      expect.arrayContaining(['status', 'data'])
    );
  });

  test('covers every MCP operation with the same hint and entity', () => {
    for (const operation of catalog.operations) {
      const found = call(operation.name);
      const receiver = operation.name.slice(0, operation.name.lastIndexOf('.'));
      expect(found.hint, operation.name).toBe(operation.hint);
      expect(table.receivers[receiver]?.entity, operation.name).toBe(
        operation.group
      );
    }
  });

  test('lists every entity a request-making member belongs to, with a label', () => {
    const listed = new Set(table.entities.map((entity) => entity.entity));
    const used = Object.values(table.receivers)
      .filter((receiver) =>
        Object.values(receiver.members).some(
          (value) =>
            value !== 'hidden' &&
            ('call' in value ? value.call.request : value.prop.request)
        )
      )
      .map((receiver) => receiver.entity);
    expect(used.filter((entity) => !listed.has(entity))).toEqual([]);
    for (const entity of table.entities) {
      expect(entity.label).not.toBe('');
      expect(entity.description).not.toBe('');
    }
    expect(table.entities.map((entity) => entity.entity)).not.toContain('core');
  });
});

describe('kind table helpers', () => {
  test('entity labels spell acronyms', () => {
    expect(entityLabel('account_managers')).toBe('Account managers');
    expect(entityLabel('crm_email_privacy')).toBe('CRM email privacy');
    expect(entityLabel('github_pull_requests')).toBe('GitHub pull requests');
  });

  test('a summary is the first sentence, links unwrapped', () => {
    expect(
      summaryOf('Rename it, e.g. to {@link Task.name}. Then more.\n\nMore.')
    ).toBe('Rename it, e.g. to Task.name.');
  });

  test('an inherited summary swaps only the base class noun', () => {
    expect(
      inheritedSummary(
        "The document's name; a markdown document's text.",
        'Document',
        'EmailThread'
      )
    ).toBe("The email thread's name; a markdown document's text.");
    expect(
      inheritedSummary('Show this image.', 'StaticImage', 'GeneratedImage')
    ).toBe('Show this image.');
  });

  test('kind text is stable', () => {
    expect(
      kindText({
        promise: { list: { record: { task: { object: ['Task'] } } } },
      })
    ).toBe('promise(list(record{task:object(Task)}))');
  });
});
