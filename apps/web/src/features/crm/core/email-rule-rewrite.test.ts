import { err, ok } from 'neverthrow';
import { describe, expect, it, vi } from 'vitest';
import type { EmailRuleSet } from './email-policy';
import {
  applyRuleRewrite,
  MAX_PERSON_NAME_LOOKUPS,
  MAX_RULE_LOOKUPS,
  namesMatch,
  parseEmailRuleSet,
  parseRuleRewriteReply,
  type RecordLookup,
  type RuleRecord,
  type RuleRewriteReply,
} from './email-rule-rewrite';

const CURRENT: EmailRuleSet = {
  schema_version: 1,
  include: [
    { kind: 'domain', domain: 'acme.example' },
    { kind: 'address', address: 'alex@partner.example' },
    { kind: 'contact', contact_id: 'contact-sam' },
  ],
};

function reply(changes: Partial<RuleRewriteReply>): RuleRewriteReply {
  return { remove_all: false, remove: [], add: [], unresolved: '', ...changes };
}

function lookupOf(records: Record<string, RuleRecord[]>) {
  return vi
    .fn<RecordLookup>()
    .mockImplementation(async (kind, value) =>
      ok(records[`${kind}:${value}`] ?? [])
    );
}

describe('applyRuleRewrite', () => {
  it('adds a looked-up person and a domain as typed, without touching the other rules', async () => {
    const lookup = lookupOf({
      'contact:Jordan Lee': [{ id: 'contact-jordan', name: 'Jordan Lee' }],
    });
    const result = await applyRuleRewrite(
      CURRENT,
      reply({
        add: [
          { kind: 'contact', value: 'Jordan Lee' },
          { kind: 'domain', value: ' @Globex.Example ' },
        ],
      }),
      lookup
    );
    expect(result._unsafeUnwrap()).toEqual({
      schema_version: 1,
      include: [
        ...CURRENT.include,
        { kind: 'contact', contact_id: 'contact-jordan' },
        { kind: 'domain', domain: 'globex.example' },
      ],
    });
  });

  it('copies an id from the current rules without looking it up', async () => {
    const lookup = lookupOf({});
    const result = await applyRuleRewrite(
      CURRENT,
      reply({
        remove: [{ kind: 'contact', value: 'contact-sam' }],
        add: [{ kind: 'domain', value: 'globex.example' }],
      }),
      lookup
    );
    expect(lookup).not.toHaveBeenCalled();
    expect(result._unsafeUnwrap().include).toEqual([
      { kind: 'domain', domain: 'acme.example' },
      { kind: 'address', address: 'alex@partner.example' },
      { kind: 'domain', domain: 'globex.example' },
    ]);
  });

  it('never adds an id the model made up: an unknown id is looked up like a name', async () => {
    const result = await applyRuleRewrite(
      CURRENT,
      reply({ add: [{ kind: 'company', value: 'company-invented' }] }),
      lookupOf({})
    );
    expect(result._unsafeUnwrapErr()).toEqual({
      kind: 'not_found',
      rule: 'company',
      value: 'company-invented',
    });
  });

  it('refuses a one-word name that matches several records, even when one record has exactly that name', async () => {
    const lookup = lookupOf({
      'contact:Alice': [
        { id: 'contact-alice', name: 'Alice' },
        { id: 'contact-alice-mills', name: 'Alice Mills' },
        { id: 'contact-alice-deng', name: 'Alice Deng' },
      ],
      'contact:Jean-Luc': [
        { id: 'contact-jean-luc', name: 'Jean-Luc' },
        { id: 'contact-jean-luc-moreau', name: 'Jean-Luc Moreau' },
      ],
      'company:Globex': [
        { id: 'company-globex', name: 'Globex' },
        { id: 'company-globex-labs', name: 'Globex Labs' },
      ],
    });
    for (const [kind, value] of [
      ['contact', 'Alice'],
      ['contact', 'Jean-Luc'],
      ['company', 'Globex'],
    ] as const) {
      const result = await applyRuleRewrite(
        CURRENT,
        reply({ add: [{ kind, value }] }),
        lookup
      );
      expect(result._unsafeUnwrapErr()).toEqual({
        kind: 'ambiguous',
        rule: kind,
        value,
      });
    }
  });

  it('picks the one thread whose subject is exactly a one-word search', async () => {
    const lookup = lookupOf({
      'thread:Invoice': [
        { id: 'thread-invoice', name: 'Invoice' },
        { id: 'thread-invoice-may', name: 'Invoice for May' },
      ],
    });
    const result = await applyRuleRewrite(
      CURRENT,
      reply({ add: [{ kind: 'thread', value: 'Invoice' }] }),
      lookup
    );
    expect(result._unsafeUnwrap().include).toContainEqual({
      kind: 'thread',
      thread_id: 'thread-invoice',
    });
  });

  it('refuses a name that matches several records unless exactly one has that full name', async () => {
    const lookup = lookupOf({
      'contact:Sam': [
        { id: 'contact-sam', name: 'Sam Rivera' },
        { id: 'contact-sam-2', name: 'Sam Chen' },
      ],
      'contact:Sam Chen': [
        { id: 'contact-sam-2', name: 'Sam Chen' },
        { id: 'contact-sam-3', name: 'Sam Chenoweth' },
      ],
    });
    const vague = await applyRuleRewrite(
      CURRENT,
      reply({ add: [{ kind: 'contact', value: 'Sam' }] }),
      lookup
    );
    expect(vague._unsafeUnwrapErr()).toEqual({
      kind: 'ambiguous',
      rule: 'contact',
      value: 'Sam',
    });

    const exact = await applyRuleRewrite(
      CURRENT,
      reply({ add: [{ kind: 'contact', value: 'Sam Chen' }] }),
      lookup
    );
    expect(exact._unsafeUnwrap().include).toContainEqual({
      kind: 'contact',
      contact_id: 'contact-sam-2',
    });
  });

  it('removes a person by name among the people the rules share, ignoring others with that name', async () => {
    const lookup = lookupOf({
      'contact:Sam': [
        { id: 'contact-sam', name: 'Sam Rivera' },
        { id: 'contact-sam-2', name: 'Sam Chen' },
      ],
    });
    const result = await applyRuleRewrite(
      CURRENT,
      reply({ remove: [{ kind: 'contact', value: 'Sam' }] }),
      lookup
    );
    expect(result._unsafeUnwrap().include).toEqual([
      { kind: 'domain', domain: 'acme.example' },
      { kind: 'address', address: 'alex@partner.example' },
    ]);
  });

  it('skips removing something the rules do not share, and looks nothing up for it', async () => {
    const lookup = lookupOf({});
    const result = await applyRuleRewrite(
      CURRENT,
      reply({
        remove: [
          { kind: 'company', value: 'Globex' },
          { kind: 'domain', value: 'globex.example' },
        ],
        add: [{ kind: 'address', value: 'Kim@Globex.Example' }],
      }),
      lookup
    );
    expect(lookup).not.toHaveBeenCalled();
    expect(result._unsafeUnwrap().include).toEqual([
      ...CURRENT.include,
      { kind: 'address', address: 'kim@globex.example' },
    ]);
  });

  it('starts over when asked to share only what is named', async () => {
    const result = await applyRuleRewrite(
      CURRENT,
      reply({
        remove_all: true,
        add: [
          { kind: 'domain', value: 'acme.example' },
          { kind: 'domain', value: 'acme.example' },
        ],
      }),
      lookupOf({})
    );
    expect(result._unsafeUnwrap().include).toEqual([
      { kind: 'domain', domain: 'acme.example' },
    ]);
  });

  it('answers unchanged when the result shares exactly what the rules already share', async () => {
    const result = await applyRuleRewrite(
      CURRENT,
      reply({ add: [{ kind: 'domain', value: 'ACME.example' }] }),
      lookupOf({})
    );
    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'unchanged' });
  });

  it('passes on what the model could not do instead of applying a partial change', async () => {
    const lookup = lookupOf({});
    const result = await applyRuleRewrite(
      CURRENT,
      reply({
        add: [{ kind: 'domain', value: 'globex.example' }],
        unresolved: 'Rules can only include email, not block it.',
      }),
      lookup
    );
    expect(result._unsafeUnwrapErr()).toEqual({
      kind: 'unresolved',
      message: 'Rules can only include email, not block it.',
    });
    expect(lookup).not.toHaveBeenCalled();
  });

  it('refuses more lookups than the cap before looking anything up', async () => {
    const lookup = lookupOf({});
    const add = Array.from({ length: MAX_RULE_LOOKUPS + 1 }, (_, index) => ({
      kind: 'thread' as const,
      value: `subject:"Renewal ${index}"`,
    }));
    const result = await applyRuleRewrite(CURRENT, reply({ add }), lookup);
    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'too_many' });
    expect(lookup).not.toHaveBeenCalled();
  });

  it('looks up at most a few people by name, but any number by address', async () => {
    const lookup = lookupOf({});
    const names = Array.from(
      { length: MAX_PERSON_NAME_LOOKUPS + 1 },
      (_, index) => ({ kind: 'contact' as const, value: `Person ${index}` })
    );
    const byName = await applyRuleRewrite(
      CURRENT,
      reply({ add: names }),
      lookup
    );
    expect(byName._unsafeUnwrapErr()).toEqual({ kind: 'too_many_people' });
    expect(lookup).not.toHaveBeenCalled();

    const addresses = names.map((_, index) => ({
      kind: 'contact' as const,
      value: `person${index}@globex.example`,
    }));
    const byAddress = await applyRuleRewrite(
      CURRENT,
      reply({ add: addresses }),
      lookupOf(
        Object.fromEntries(
          addresses.map(({ value }, index) => [
            `contact:${value}`,
            [{ id: `contact-${index}` }],
          ])
        )
      )
    );
    expect(byAddress._unsafeUnwrap().include).toHaveLength(
      CURRENT.include.length + addresses.length
    );
  });

  it('stops when a removal names a record that does not exist, instead of reporting success', async () => {
    const result = await applyRuleRewrite(
      CURRENT,
      reply({
        remove: [{ kind: 'contact', value: 'Bob Smith' }],
        add: [{ kind: 'domain', value: 'globex.example' }],
      }),
      lookupOf({})
    );
    expect(result._unsafeUnwrapErr()).toEqual({
      kind: 'not_found',
      rule: 'contact',
      value: 'Bob Smith',
    });
  });

  it('looks nothing up for removals when starting over', async () => {
    const lookup = lookupOf({});
    const result = await applyRuleRewrite(
      CURRENT,
      reply({
        remove_all: true,
        remove: [{ kind: 'contact', value: 'Sam' }],
        add: [{ kind: 'domain', value: 'globex.example' }],
      }),
      lookup
    );
    expect(lookup).not.toHaveBeenCalled();
    expect(result._unsafeUnwrap().include).toEqual([
      { kind: 'domain', domain: 'globex.example' },
    ]);
  });

  it('reports a failed lookup as unavailable', async () => {
    const result = await applyRuleRewrite(
      CURRENT,
      reply({ add: [{ kind: 'thread', value: 'from:kim@globex.example' }] }),
      vi.fn<RecordLookup>().mockResolvedValue(err('failed'))
    );
    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'unavailable' });
  });
});

describe('namesMatch', () => {
  it('matches whole words in any order, never part of a word', () => {
    expect(namesMatch('Dan Reyes', 'dan')).toBe(true);
    expect(namesMatch('Reyes, Dan', 'Dan Reyes')).toBe(true);
    expect(namesMatch('Jordan Danforth', 'Dan')).toBe(false);
    expect(namesMatch(undefined, 'Dan')).toBe(false);
    expect(namesMatch('Dan Reyes', '  ')).toBe(false);
  });
});

describe('parsing', () => {
  it('reads only well-formed rule sets from the editor', () => {
    expect(parseEmailRuleSet(JSON.stringify(CURRENT))).toEqual(CURRENT);
    expect(parseEmailRuleSet('{"schema_version":1,')).toBeUndefined();
    expect(
      parseEmailRuleSet(
        '{"schema_version":1,"include":[{"domain":"a.example"}]}'
      )
    ).toBeUndefined();
  });

  it('accepts only replies in the requested shape', () => {
    expect(
      parseRuleRewriteReply(reply({ add: [{ kind: 'domain', value: 'a.b' }] }))
    ).toEqual(reply({ add: [{ kind: 'domain', value: 'a.b' }] }));
    expect(
      parseRuleRewriteReply({ ...reply({}), rules: CURRENT.include })
    ).toBeUndefined();
    expect(
      parseRuleRewriteReply({
        ...reply({}),
        add: [{ kind: 'label', value: 'VIP' }],
      })
    ).toBeUndefined();
  });
});
