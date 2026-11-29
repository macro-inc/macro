import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import {
  type CrmScopedEmail,
  crmScopedEmail,
  graphqlTargetFilters,
  jsonDepth,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import { buildCrmActivitySoupInput } from './activity-options';
import { companyEmailsArgs, companyEmailsSoupInput } from './company-emails';
import { contactEmailsArgs, contactEmailsSoupInput } from './contact-emails';
import type { CrmEmailListState } from './email-filter';
import {
  noRecordItemsSoupInput,
  recordCallsSoupInput,
  recordFilesSoupInput,
  recordReferencesSoupInput,
} from './record-items';

const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);

const LINK_ID = '00000000-0000-4000-8000-0000000000a1';

const domains = (count: number) =>
  Array.from({ length: count }, (_, i) => `Team-${i}.Example.com`);
const addresses = (count: number) =>
  Array.from({ length: count }, (_, i) => `Person.${i}@Example.com`);

const states: fc.Arbitrary<CrmEmailListState> = fc.record({
  view: fc.constantFrom('team' as const, 'me' as const),
  signalView: fc.constantFrom('signal' as const, 'all' as const),
  primaryLinkId: fc.constantFrom(undefined, LINK_ID),
});

const ALL_STATES: CrmEmailListState[] = (['team', 'me'] as const).flatMap(
  (view) =>
    (['signal', 'all'] as const).flatMap((signalView) =>
      [undefined, LINK_ID].map((primaryLinkId) => ({
        view,
        signalView,
        primaryLinkId,
      }))
    )
);

const rest = (args: Parameters<typeof makeGraphqlSoupInput>[0]) =>
  JSON.stringify(makeGraphqlSoupInput(args));

/** The REST translation of a mail list with every target pinned to nil. */
const restMatchNothing = () =>
  rest({
    params: { limit: 100, sort_method: 'updated_at' },
    body: {
      calf: { l: { id: NIL_UUID } },
      df: { l: { id: NIL_UUID } },
      chanf: { l: { ChannelId: NIL_UUID } },
      cthf: { l: { ThreadId: NIL_UUID } },
      cf: { l: { cid: NIL_UUID } },
      pf: { l: { pid: NIL_UUID } },
      callf: { l: { CallId: NIL_UUID } },
      ccf: { l: { id: NIL_UUID } },
      fef: { l: { id: NIL_UUID } },
      emailView: 'all',
      ef: { l: { ThreadId: NIL_UUID } },
    },
  });

const value = fc.oneof(
  fc.constantFrom('example.com', 'Example.COM', 'mail.example.org'),
  fc.stringMatching(/^[A-Za-z0-9.@-]{1,24}$/)
);

type EmailValue = { domain?: string; complete?: string };

/** Every literal leaf of an encoded GraphQL expression. */
function literals(expr: unknown, out: unknown[] = []): unknown[] {
  if (typeof expr !== 'object' || expr === null) return out;
  if ('literal' in expr) {
    out.push(expr.literal);
    return out;
  }
  for (const child of Object.values(expr)) literals(child, out);
  return out;
}

/**
 * Fails if `value` holds a CRM scope that is not paired with its tree as
 * before: each scope value in all four directions.
 */
function expectScopeCarriesTree(value: unknown): number {
  if (typeof value !== 'object' || value === null) return 0;
  let scopes = 0;
  if ('crmScope' in value && value.crmScope != null) {
    scopes++;
    const scope = value.crmScope as {
      domains?: string[];
      addresses?: string[];
    };
    expect('tree' in value && value.tree != null).toBe(true);
    const leaves = new Set(
      literals((value as { tree?: unknown }).tree).map((leaf) =>
        JSON.stringify(leaf)
      )
    );
    const scoped = scope.domains
      ? scope.domains.map((domain): EmailValue => ({ domain }))
      : (scope.addresses ?? []).map((complete): EmailValue => ({ complete }));
    expect(scoped.length).toBeGreaterThan(0);
    for (const emailValue of scoped) {
      for (const direction of ['sender', 'cc', 'bcc', 'recipient']) {
        const leaf = JSON.stringify({ [direction]: emailValue });
        if (!leaves.has(leaf)) expect.fail(`no ${leaf} beside the scope`);
      }
    }
  }
  for (const child of Object.values(value))
    scopes += expectScopeCarriesTree(child);
  return scopes;
}

describe('CRM email list inputs', () => {
  it.each([
    ['company', 20],
    ['company', 40],
    ['contact', 250],
    ['contact', 500],
  ] as const)(
    'a %s list of %i values equals the REST translation',
    (kind, count) => {
      for (const state of ALL_STATES) {
        const graphql =
          kind === 'company'
            ? companyEmailsSoupInput(domains(count), state)
            : contactEmailsSoupInput(addresses(count), state);
        const args =
          kind === 'company'
            ? companyEmailsArgs(domains(count), state)
            : contactEmailsArgs(addresses(count), state);
        expect(JSON.stringify(graphql)).toBe(rest(args));
        expect(expectScopeCarriesTree(graphql)).toBe(1);
      }
    }
  );

  it('equals the REST translation for any list and view', () => {
    fc.assert(
      fc.property(
        fc.constantFrom('company' as const, 'contact' as const),
        fc.array(value, { maxLength: 80 }),
        states,
        (kind, values, state) => {
          const graphql =
            kind === 'company'
              ? companyEmailsSoupInput(values, state)
              : contactEmailsSoupInput(values, state);
          const args =
            kind === 'company'
              ? companyEmailsArgs(values, state)
              : contactEmailsArgs(values, state);
          expect(JSON.stringify(graphql)).toBe(
            values.length ? rest(args) : restMatchNothing()
          );
          expect(expectScopeCarriesTree(graphql)).toBe(values.length ? 1 : 0);
        }
      ),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it.each(['company', 'contact'] as const)(
    'a %s list with no values matches nothing in every view',
    (kind) => {
      for (const state of ALL_STATES) {
        const graphql =
          kind === 'company'
            ? companyEmailsSoupInput([], state)
            : contactEmailsSoupInput([], state);
        expect(JSON.stringify(graphql)).toBe(restMatchNothing());
      }
    }
  );

  it.each([250, 500])(
    'regroups a scope of %i addresses within the depth limit',
    (count) => {
      const input = contactEmailsSoupInput(addresses(count), ALL_STATES[0]);
      expect(
        jsonDepth(input.initial.filters?.emailFilter?.tree)
      ).toBeLessThanOrEqual(62);
    }
  );
});

describe('CRM scopes', () => {
  const caller = literalTree({ importance: true });

  it('builds the scope with its tree, ANDed after the caller filter', () => {
    const scoped = crmScopedEmail({ domains: ['Example.com'] }, caller);
    expect(scoped?.crmScope).toEqual({ domains: ['example.com'] });
    expect(
      graphqlTargetFilters({}, { crmScopedEmail: scoped }).emailFilter
    ).toEqual({
      crmScope: { domains: ['example.com'] },
      tree: {
        and: {
          left: { literal: { importance: true } },
          right: {
            or: {
              left: {
                or: {
                  left: { literal: { sender: { domain: 'example.com' } } },
                  right: { literal: { cc: { domain: 'example.com' } } },
                },
              },
              right: {
                or: {
                  left: { literal: { bcc: { domain: 'example.com' } } },
                  right: { literal: { recipient: { domain: 'example.com' } } },
                },
              },
            },
          },
        },
      },
    });
  });

  it('sets no scope for an empty list', () => {
    expect(crmScopedEmail({ addresses: [] }, caller)).toBeUndefined();
  });

  it('refuses domains and addresses together', () => {
    expect(() =>
      crmScopedEmail({ domains: ['example.com'], addresses: ['a@example.com'] })
    ).toThrow('CRM domains and addresses together');
    expect(
      crmScopedEmail({ domains: [], addresses: ['A@example.com'] })?.crmScope
    ).toEqual({ addresses: ['a@example.com'] });
  });

  it('refuses a scope beside a separate email filter', () => {
    const scoped = crmScopedEmail({ addresses: ['a@example.com'] });
    expect(() =>
      graphqlTargetFilters({ ef: caller }, { crmScopedEmail: scoped })
    ).toThrow('a CRM scope beside a separate email filter');
  });

  it('cannot be passed without its tree', () => {
    const scopeAlone = { crmScope: { domains: ['example.com'] } };
    const accept = (scoped: CrmScopedEmail) => scoped;
    // @ts-expect-error A CRM scope is only accepted with its tree.
    expect(accept(scopeAlone)).toBe(scopeAlone);
  });

  it('cannot be built outside crmScopedEmail', () => {
    const handBuilt = { crmScope: { domains: ['example.com'] }, tree: caller };
    const accept = (scoped: CrmScopedEmail) => scoped;
    // @ts-expect-error Only crmScopedEmail builds a CrmScopedEmail.
    expect(accept(handBuilt)).toBe(handBuilt);
  });
});

describe('every CRM Soup input builder', () => {
  const company = {
    type: 'company' as const,
    id: '00000000-0000-4000-8000-0000000000c1',
    domains: domains(3),
  };
  const contact = {
    type: 'contact' as const,
    id: '00000000-0000-4000-8000-0000000000c2',
    emails: addresses(3),
  };
  const BUILDERS: [string, () => unknown, number][] = [
    ...ALL_STATES.flatMap((state): [string, () => unknown, number][] => [
      ['company emails', () => companyEmailsSoupInput(domains(2), state), 1],
      ['contact emails', () => contactEmailsSoupInput(addresses(2), state), 1],
      [
        'company emails, no domains',
        () => companyEmailsSoupInput([], state),
        0,
      ],
      [
        'contact emails, no addresses',
        () => contactEmailsSoupInput([], state),
        0,
      ],
    ]),
    ...(['tasks', 'notes', 'calls', 'email'] as const).map(
      (tab): [string, () => unknown, number] => [
        `${tab} activity`,
        () => buildCrmActivitySoupInput(tab),
        0,
      ]
    ),
    ...[company, contact].flatMap(
      (scope): [string, () => unknown, number][] => [
        [`${scope.type} files`, () => recordFilesSoupInput(scope), 0],
        [`${scope.type} calls`, () => recordCallsSoupInput(scope), 0],
        [`${scope.type} references`, () => recordReferencesSoupInput(scope), 0],
      ]
    ),
    ['no record', noRecordItemsSoupInput, 0],
  ];

  it.each(BUILDERS)(
    '%s sends a CRM scope only with its tree',
    (_name, build, scopes) => {
      expect(expectScopeCarriesTree(build())).toBe(scopes);
    }
  );
});
