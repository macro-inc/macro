import { inputHasCrmAssociation } from '@queries/soup/crm-association';
import {
  type CrmScopedEmail,
  crmScopedEmail,
  graphqlTargetFilters,
  jsonDepth,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import type { useSoupItemsQuery } from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import fc from 'fast-check';
import { createComputed, createMemo, createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { buildCrmActivitySoupInput } from './activity-options';
import {
  companyEmailsSoupInput,
  useCompanyEmailsQuery,
} from './company-emails';
import {
  contactEmailsSoupInput,
  useContactEmailsQuery,
} from './contact-emails';
import { crmEmailListCases } from './crm-input-cases.fixtures';
import type {
  CrmEmailListState,
  EmailSignalView,
  EmailView,
} from './email-filter';
import {
  noRecordItemsSoupInput,
  recordCallsSoupInput,
  recordFilesSoupInput,
  recordReferencesSoupInput,
} from './record-items';

const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);

const LINK_ID = '00000000-0000-4000-8000-0000000000a1';
const COMPANY_ID = '00000000-0000-4000-8000-0000000000c1';
const CONTACT_ID = '00000000-0000-4000-8000-0000000000c2';

const domains = (count: number) =>
  Array.from({ length: count }, (_, i) => `Team-${i}.Example.com`);
const addresses = (count: number) =>
  Array.from({ length: count }, (_, i) => `Person.${i}@Example.com`);
const companyScope = (values: string[]) => ({
  type: 'company' as const,
  id: COMPANY_ID,
  domains: values,
});
const contactScope = (values: string[]) => ({
  type: 'contact' as const,
  id: CONTACT_ID,
  emails: values,
});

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
  it('sends the first page and input key each mail list sent before', () => {
    const cases = Object.entries(crmEmailListCases());
    expect(cases.length).toBe(48);
    for (const [name, { scope, state }] of cases)
      expect(
        firstPageRecord(
          scope.type === 'company'
            ? companyEmailsSoupInput(scope, state)
            : contactEmailsSoupInput(scope, state)
        ),
        name
      ).toEqual(recordedFirstPage(name));
  });

  it('sends the CRM scope with its tree and record association for any list and view', () => {
    fc.assert(
      fc.property(
        fc.constantFrom('company' as const, 'contact' as const),
        fc.array(value, { maxLength: 80 }),
        states,
        (kind, values, state) => {
          const input =
            kind === 'company'
              ? companyEmailsSoupInput(companyScope(values), state)
              : contactEmailsSoupInput(contactScope(values), state);
          expect(expectScopeCarriesTree(input)).toBe(values.length ? 1 : 0);
          expect(input.filters?.crmAssociation).toEqual(
            kind === 'company'
              ? { company: COMPANY_ID }
              : { contact: CONTACT_ID }
          );
          expect(inputHasCrmAssociation({ initial: input })).toBe(true);
        }
      ),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it('reads property-linked threads without domains or addresses while keeping Me and Signal', () => {
    const teamAll = companyEmailsSoupInput(companyScope([]), {
      view: 'team',
      signalView: 'all',
      primaryLinkId: LINK_ID,
    });
    expect(teamAll.filters?.crmAssociation).toEqual({ company: COMPANY_ID });
    expect(teamAll.filters?.emailFilter).toBeUndefined();

    const meSignal = contactEmailsSoupInput(contactScope([]), {
      view: 'me',
      signalView: 'signal',
      primaryLinkId: LINK_ID,
    });
    expect(meSignal.filters?.crmAssociation).toEqual({ contact: CONTACT_ID });
    expect(meSignal.filters?.emailFilter).toEqual({
      tree: {
        and: {
          left: { literal: { importance: true } },
          right: { literal: { owner: LINK_ID } },
        },
      },
    });
  });

  it.each(['company', 'contact'] as const)(
    'a %s list without a loaded record scope matches nothing in every view',
    (kind) => {
      for (const state of ALL_STATES) {
        const input =
          kind === 'company'
            ? companyEmailsSoupInput(undefined, state)
            : contactEmailsSoupInput(undefined, state);
        expect(input.filters).toEqual(noRecordItemsSoupInput().filters);
      }
    }
  );

  it('enables record email queries even without domains or addresses, and gates Me on primary inbox', () => {
    createRoot((dispose) => {
      const [company, setCompany] = createSignal<
        ReturnType<typeof companyScope> | undefined
      >();
      const [contact] = createSignal<
        ReturnType<typeof contactScope> | undefined
      >(contactScope([]));
      const [view, setView] = createSignal<EmailView>('team');
      const [signal] = createSignal<EmailSignalView>('all');
      const [linkId, setLinkId] = createSignal<string | undefined>();
      const createQuery = vi.fn<typeof useSoupItemsQuery>(
        () => ({}) as ReturnType<typeof useSoupItemsQuery>
      );

      useCompanyEmailsQuery(createQuery, company, view, signal, linkId);
      useContactEmailsQuery(createQuery, contact, view, signal, linkId);

      const [, companyOptions] = createQuery.mock.calls[0];
      const [, contactOptions] = createQuery.mock.calls[1];

      expect(companyOptions?.()).toEqual({ enabled: false });
      expect(contactOptions?.()).toEqual({ enabled: true });

      setCompany(companyScope([]));
      expect(companyOptions?.()).toEqual({ enabled: true });

      setView('me');
      expect(companyOptions?.()).toEqual({ enabled: false });
      expect(contactOptions?.()).toEqual({ enabled: false });

      setLinkId(LINK_ID);
      expect(companyOptions?.()).toEqual({ enabled: true });
      expect(contactOptions?.()).toEqual({ enabled: true });
      dispose();
    });
  });

  it.each(['company', 'contact'] as const)(
    "a %s's recent emails read the Emails list's mail, five threads a page",
    (kind) => {
      const state: CrmEmailListState = {
        view: 'team',
        signalView: 'all',
        primaryLinkId: LINK_ID,
      };
      const list =
        kind === 'company'
          ? companyEmailsSoupInput(companyScope(domains(2)), state)
          : contactEmailsSoupInput(contactScope(addresses(2)), state);
      const preview =
        kind === 'company'
          ? companyEmailsSoupInput(companyScope(domains(2)), {
              ...state,
              pageSize: 5,
            })
          : contactEmailsSoupInput(contactScope(addresses(2)), {
              ...state,
              pageSize: 5,
            });
      expect(list.limit).toBe(100);
      expect(preview).toEqual({ ...list, limit: 5 });
    }
  );

  it.each([250, 500])(
    'regroups a scope of %i addresses within the depth limit',
    (count) => {
      const input = contactEmailsSoupInput(
        contactScope(addresses(count)),
        ALL_STATES[0]
      );
      expect(jsonDepth(input.filters?.emailFilter?.tree)).toBeLessThanOrEqual(
        62
      );
    }
  );

  it('matches all own connected mailboxes in Me view when multiple ownLinkIds are supplied', () => {
    const secondary = '00000000-0000-4000-8000-0000000000a2';
    const input = companyEmailsSoupInput(companyScope(['example.com']), {
      view: 'me',
      signalView: 'all',
      primaryLinkId: LINK_ID,
      ownLinkIds: [LINK_ID, secondary],
    });
    expect(expectScopeCarriesTree(input)).toBe(1);
    const leaves = literals(input.filters?.emailFilter?.tree);
    expect(leaves).toContainEqual({ owner: LINK_ID });
    expect(leaves).toContainEqual({ owner: secondary });
    expect(input.filters?.emailFilter?.tree).toMatchObject({
      and: {
        left: {
          or: {
            left: { literal: { owner: LINK_ID } },
            right: { literal: { owner: secondary } },
          },
        },
      },
    });

    // Single ownLinkId produces the exact same shape as primaryLinkId alone.
    expect(
      companyEmailsSoupInput(companyScope(['example.com']), {
        view: 'me',
        signalView: 'all',
        primaryLinkId: LINK_ID,
        ownLinkIds: [LINK_ID],
      })
    ).toEqual(
      companyEmailsSoupInput(companyScope(['example.com']), {
        view: 'me',
        signalView: 'all',
        primaryLinkId: LINK_ID,
      })
    );
  });

  it('bounds owner OR terms, page limit, and re-reads across N=100 and 2N=200 account rows', () => {
    const secondary = '00000000-0000-4000-8000-0000000000a2';
    const tertiary = '00000000-0000-4000-8000-0000000000a3';
    const sameLinkIds = (
      left: readonly string[] | undefined,
      right: readonly string[] | undefined
    ) =>
      left === right ||
      (!!left &&
        !!right &&
        left.length === right.length &&
        left.every((id, index) => id === right[index]));

    const measure = (totalThreads: number, unrelatedSharedLinks: number) =>
      createRoot((dispose) => {
        const [links, setLinks] = createSignal([
          { id: LINK_ID, macro_id: 'viewer', needs_reauth: false },
          { id: secondary, macro_id: 'viewer', needs_reauth: false },
          ...Array.from({ length: unrelatedSharedLinks }, (_, i) => ({
            id: `00000000-0000-4000-8000-0000000009${String(i).padStart(2, '0')}`,
            macro_id: 'shared-owner',
            needs_reauth: false,
          })),
        ]);
        const ownLinkIds = createMemo(
          () =>
            links()
              .filter((link) => link.macro_id === 'viewer')
              .map((link) => link.id),
          undefined,
          { equals: sameLinkIds }
        );

        const observed: SoupInitialInput[] = [];
        const fakeSoupQuery: typeof useSoupItemsQuery = (input, options) => {
          createComputed(() => {
            if (options?.()?.enabled === false) return;
            const current = input();
            if (current && 'limit' in current) observed.push(current);
          });
          const limit = () => {
            const current = input();
            return current && 'limit' in current ? (current.limit ?? 100) : 100;
          };
          return {
            get data() {
              return {
                entities: Array.from(
                  { length: Math.min(totalThreads, limit()) },
                  () => ({}) as never
                ),
                groups: undefined,
              };
            },
            error: null,
            isPending: false,
            isLoading: false,
            isFetching: false,
            isPlaceholderData: false,
            isFetchingNextPage: false,
            isFetchNextPageError: false,
            isEnabled: true,
            hasNextPage: totalThreads > limit(),
            hasPageData: true,
            fetchNextPage: async () => {},
            refetch: async () => {},
            resetToInitialPage: () => {},
            refresh: async () => {},
          };
        };

        const companyQuery = useCompanyEmailsQuery(
          fakeSoupQuery,
          () => companyScope(['example.com']),
          () => 'me',
          () => 'all',
          () => LINK_ID,
          100,
          ownLinkIds
        );
        const contactPreview = useContactEmailsQuery(
          fakeSoupQuery,
          () => contactScope(['buyer@example.com']),
          () => 'me',
          () => 'all',
          () => LINK_ID,
          5,
          ownLinkIds
        );

        const initialReads = observed.length;
        // Unrelated write: shared/other links update without changing viewer's own link IDs.
        setLinks((prev) => [
          ...prev.map((link) => ({ ...link })),
          {
            id: '00000000-0000-4000-8000-0000000009ff',
            macro_id: 'other-member',
            needs_reauth: true,
          },
        ]);
        const readsAfterUnrelatedWrite = observed.length - initialReads;

        // One-row update to viewer's own connected personal links re-reads each active query once.
        const beforeOwnUpdate = observed.length;
        setLinks((prev) => [
          ...prev,
          { id: tertiary, macro_id: 'viewer', needs_reauth: false },
        ]);
        const readsAfterOwnUpdate = observed.length - beforeOwnUpdate;

        const ownerLeaves = literals(
          observed[0]?.filters?.emailFilter?.tree
        ).filter(
          (leaf) => typeof leaf === 'object' && leaf !== null && 'owner' in leaf
        );
        const result = {
          ownerTerms: ownerLeaves.length,
          companyReturned: companyQuery.data?.entities.length ?? 0,
          previewReturned: contactPreview.data?.entities.length ?? 0,
          readsAfterUnrelatedWrite,
          readsAfterOwnUpdate,
        };
        dispose();
        return result;
      });

    const atN = measure(100, 5);
    const at2N = measure(200, 10);
    expect(atN).toEqual({
      ownerTerms: 2,
      companyReturned: 100,
      previewReturned: 5,
      readsAfterUnrelatedWrite: 0,
      readsAfterOwnUpdate: 2,
    });
    expect(at2N).toEqual(atN);
  });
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
      [
        'company emails',
        () => companyEmailsSoupInput(companyScope(domains(2)), state),
        1,
      ],
      [
        'contact emails',
        () => contactEmailsSoupInput(contactScope(addresses(2)), state),
        1,
      ],
      [
        'company emails, no domains',
        () => companyEmailsSoupInput(companyScope([]), state),
        0,
      ],
      [
        'contact emails, no addresses',
        () => contactEmailsSoupInput(contactScope([]), state),
        0,
      ],
      [
        'company emails, disabled',
        () => companyEmailsSoupInput(undefined, state),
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
