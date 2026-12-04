import { describe, expect, it } from 'vitest';
import { searchFiltersSchema } from '../../next-soup/core/search-filters';
import {
  applySuggestions,
  fieldsSchema,
  type Intent,
  inferIntent,
  missingFields,
  typesOverKeptText,
} from './input';
import { localFields } from './local-fields';
import { resolveRecipients } from './recipients';

describe('inference decisions', () => {
  it('starts with the strongest candidate even with low or closely matched scores', () => {
    expect(
      inferIntent([
        { intent: 'task', score: 0.8 },
        { intent: 'note', score: 0.6 },
      ])
    ).toBe('task');
    expect(inferIntent([{ intent: 'task', score: 0.39 }])).toBe('task');
    expect(
      inferIntent([
        { intent: 'task', score: 0.95 },
        { intent: 'calendar', score: 0.9 },
      ])
    ).toBe('task');
    expect(inferIntent([])).toBeUndefined();
  });
  it('clears old machine suggestions but preserves manually cleared fields', () => {
    expect(
      applySuggestions({ subject: 'old', title: '' }, ['title'], {
        subject: null,
        title: 'new',
        recipients: [],
        guests: [],
      })
    ).toMatchObject({ subject: '', title: '' });
  });
  it('shows every field but the body as typed, without Markdown escapes', () => {
    const fields = applySuggestions({}, [], {
      title: 'Fix the snake\\_case parser',
      body: 'Keep **bold** and snake\\_case',
      query: 'deploys',
      recipients: ['john\\_doe@example.com'],
      guests: [],
      searchFilters: searchFiltersSchema.parse({
        type: 'channels',
        channels: { from: [], in: ['eng\\_infra'] },
      }),
    });
    expect(fields.title).toBe('Fix the snake_case parser');
    expect(fields.body).toBe('Keep **bold** and snake\\_case');
    expect(fields.recipients).toContain('john_doe@example.com');
    expect(fields.recipients).not.toContain('\\');
    expect(JSON.parse(fields.searchFilters ?? '').channels.in).toEqual([
      'eng_infra',
    ]);
  });
  it('keeps a typed backslash and the backslashes in a code span', () => {
    const fields = applySuggestions({}, [], {
      title: 'Open C:\\\\Users and fix `\\d+\\.\\d+`, not \\` alone',
      recipients: [],
      guests: [],
    });
    expect(fields.title).toBe(
      'Open C:\\Users and fix `\\d+\\.\\d+`, not ` alone'
    );
    const longer = applySuggestions({}, [], {
      title: 'Rename `` `foo\\_bar` `` and foo\\_bar',
      recipients: [],
      guests: [],
    });
    expect(longer.title).toBe('Rename `` `foo\\_bar` `` and foo_bar');
    // An escaped backslash leaves the backtick after it to open a code span.
    const afterBackslash = applySuggestions({}, [], {
      title: '\\\\`foo\\_bar` and \\`x\\_y`',
      recipients: [],
      guests: [],
    });
    expect(afterBackslash.title).toBe('\\`foo\\_bar` and `x_y`');
  });
  it.each<Intent>([
    'ai',
    'search',
    'email',
    'note',
    'task',
    'calendar',
    'message',
  ])('accepts a complete %s snapshot', (intent) => {
    expect(
      missingFields({
        intent,
        id: 'id',
        text: 'Some content',
        fields: fieldsSchema.parse({
          title: 'Title',
          recipients: 'john@example.com',
          body: 'Hello',
          subject: 'Subject',
          start: '2026-10-10T15:00',
          end: '2026-10-10T16:00',
        }),
      })
    ).toBeUndefined();
  });
  it('rejects an event ending before it starts', () => {
    expect(
      missingFields({
        intent: 'calendar',
        id: 'id',
        text: 'Call',
        fields: fieldsSchema.parse({
          title: 'Call',
          start: '2026-10-10T15:00',
          end: '2026-10-10T14:00',
        }),
      })
    ).toContain('valid start');
  });
});

describe('recipient matching', () => {
  const people = [
    {
      id: 'john-a',
      label: 'John Adams',
      email: 'john.a@example.com',
      kind: 'user' as const,
    },
    {
      id: 'john-b',
      label: 'John Baker',
      email: 'john.b@example.com',
      kind: 'user' as const,
    },
  ];
  it('requires a choice for ambiguous first names', () => {
    expect(resolveRecipients('John', people, true).unresolved).toEqual([
      'John',
    ]);
  });
  it('resolves a unique first name and exact addresses', () => {
    expect(
      resolveRecipients('John', people.slice(0, 1), false).recipients
    ).toEqual(people.slice(0, 1));
    expect(
      resolveRecipients('john.b@example.com', people, true).recipients
    ).toEqual(people.slice(1));
  });
  it('accepts external email addresses only for email/invites', () => {
    expect(
      resolveRecipients('external@example.com', [], true).recipients
    ).toHaveLength(1);
    expect(
      resolveRecipients('external@example.com', [], false).unresolved
    ).toHaveLength(1);
  });
});

it('uses the shared email validator for inferred external recipients', () => {
  for (const address of [
    '<a@example.com>',
    'a@example..com',
    'a@example.com.',
  ]) {
    expect(resolveRecipients(address, [], true).unresolved).toEqual([address]);
  }
});

it('preserves manually removed recurrence and copy recipients through subsequent predictions', () => {
  const config = {
    frequency: 'WEEKLY' as const,
    interval: 1,
    byDay: ['MO' as const],
    ends: { kind: 'never' as const },
  };
  const previous = fieldsSchema.parse({
    recurrence: '',
    cc: '',
    bcc: 'private@example.org',
  });
  expect(
    applySuggestions(previous, ['recurrence', 'cc', 'bcc'], {
      recurrence: config,
      cc: ['Julia'],
      bcc: ['another@example.org'],
      recipients: [],
      guests: [],
    })
  ).toMatchObject({ recurrence: '', cc: '', bcc: 'private@example.org' });
  expect(
    applySuggestions(previous, [], {
      recurrence: config,
      recipients: [],
      guests: [],
    }).recurrence
  ).toBe(JSON.stringify(config));
});

it('allows email delivery to copy recipients without requiring To', () => {
  expect(
    missingFields({
      intent: 'email',
      text: 'Send the update',
      id: 'id',
      fields: fieldsSchema.parse({
        subject: 'Update',
        body: 'Hello',
        bcc: 'private@example.org',
      }),
    })
  ).toBeUndefined();
});

it('preserves the entire source instead of guessing where an outgoing body begins', () => {
  const text = 'email Julia about the report that failed\nPlease investigate';
  expect(localFields(text, 'email')).toEqual({ body: text });
  expect(localFields(text, 'message')).toEqual({ body: text });
});

it('writes the links and mentions in a search as their words', () => {
  const link =
    '<m-link>{"url":"mailto:ana@example.com","text":"ana@example.com","title":""}</m-link>';
  const person =
    '<m-user-mention>{"userId":"macro|sam@example.com","email":"sam@example.com"}</m-user-mention>';
  // The source shown while extraction runs.
  expect(
    applySuggestions(
      {},
      [],
      localFields(`search for docs from ${link} about in\\_progress`, 'search')
    )
  ).toEqual({
    query: 'search for docs from ana@example.com about in_progress',
  });
  // A query the model copied from it.
  expect(applySuggestions({}, [], { query: `notes ${person} shared` })).toEqual(
    { query: 'notes sam@example.com shared' }
  );
});

it('keeps a complete Markdown note and a structural first-line title', () => {
  const text = '# Research\n\n- First finding\n- Second finding';
  expect(localFields(text, 'note')).toEqual({ title: 'Research', body: text });
});

describe('a kept draft typed over', () => {
  const kept = 'search messages from julia about budget';

  it('starts over when the first edit replaces the selected text', () => {
    expect(typesOverKeptText(kept, 'a')).toBe(true);
    expect(typesOverKeptText(kept, 's')).toBe(true);
    expect(typesOverKeptText(kept, 't')).toBe(true);
    expect(typesOverKeptText(kept, 'atlas roadmap')).toBe(true);
  });

  it('keeps going when the first edit inserts or deletes anywhere', () => {
    expect(typesOverKeptText(kept, `${kept} 2026`)).toBe(false);
    expect(typesOverKeptText(kept, kept.slice(0, -1))).toBe(false);
    expect(typesOverKeptText(kept, `type:email ${kept}`)).toBe(false);
    expect(
      typesOverKeptText(
        kept,
        'search messages and docs from julia about budget'
      )
    ).toBe(false);
    expect(typesOverKeptText(kept, 'search from julia about budget')).toBe(
      false
    );
  });
});
