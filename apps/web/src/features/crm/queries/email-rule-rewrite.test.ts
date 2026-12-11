import { useAiUsageLimitState } from '@core/constant/AiUsageLimitState';
import type { CrmCompanyEntity } from '@entity';
import { NOOP_SPAN } from '@macro-inc/observability';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import { err, ok } from 'neverthrow';
import { expect, it, vi } from 'vitest';
import type { EmailRuleSet } from '../core/email-policy';
import type { RuleRewriteReply } from '../core/email-rule-rewrite';
import {
  type RuleRewriteDependencies,
  rewriteEmailRules,
} from './email-rule-rewrite';

const RULES: EmailRuleSet = {
  schema_version: 1,
  include: [{ kind: 'domain', domain: 'acme.example' }],
};

function completedWith(result: unknown) {
  return ok({
    outcome: { status: 'completed' as const, result },
    toolActivity: [],
  });
}

function completed(reply: Partial<RuleRewriteReply>) {
  return completedWith({
    remove_all: false,
    remove: [],
    add: [],
    unresolved: '',
    ...reply,
  });
}

function crmCompany(id: string, name: string): CrmCompanyEntity {
  return {
    id,
    type: 'crm_company',
    name,
    teamId: 'team-1',
    ownerId: 'team-1',
    hidden: false,
    domains: [],
  };
}

function contact(id: string, name: string): CrmContactResponse {
  return {
    id,
    name,
    createdAt: '2026-12-01T00:00:00Z',
    updatedAt: '2026-12-01T00:00:00Z',
    firstInteraction: '2026-12-01T00:00:00Z',
    lastInteraction: '2026-12-01T00:00:00Z',
    hidden: false,
  };
}

function dependencies(
  reply: ReturnType<
    RuleRewriteDependencies['cognition']['structuredCompletion']
  >
) {
  return {
    storage: {
      searchContacts: vi
        .fn<RuleRewriteDependencies['storage']['searchContacts']>()
        .mockResolvedValue(
          ok({ contacts: [contact('contact-jordan', 'Jordan Lee')] })
        ),
      getContactByEmail: vi
        .fn<RuleRewriteDependencies['storage']['getContactByEmail']>()
        .mockResolvedValue(ok({ contact: contact('contact-kim', 'Kim Park') })),
      getCompanyByDomain: vi
        .fn<RuleRewriteDependencies['storage']['getCompanyByDomain']>()
        .mockResolvedValue(ok({ company: undefined })),
    },
    search: {
      search: vi.fn<RuleRewriteDependencies['search']['search']>(),
    },
    cognition: {
      structuredCompletion: vi
        .fn<RuleRewriteDependencies['cognition']['structuredCompletion']>()
        .mockReturnValue(reply),
    },
    findCompanies: vi.fn<RuleRewriteDependencies['findCompanies']>(),
  } satisfies RuleRewriteDependencies;
}

function emailResult(
  threadId: string,
  linkId: string
): UnifiedSearchResponseItem {
  return {
    type: 'email',
    id: threadId,
    thread_id: threadId,
    link_id: linkId,
    subject: 'Renewal terms',
    owner_id: 'macro|owner@example.com',
    user_id: 'macro|owner@example.com',
    participants: [],
    email_message_search_results: [],
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
    inbox_visible: true,
    is_draft: false,
    is_important: false,
    is_read: true,
  };
}

const rewrite = (deps: RuleRewriteDependencies, instruction: string) =>
  rewriteEmailRules(deps, {
    instruction,
    rules: RULES,
    linkId: 'link-1',
    parent: NOOP_SPAN,
    signal: new AbortController().signal,
  });

it('asks a tool-free completion for changes and resolves people by address or name', async () => {
  const deps = dependencies(
    Promise.resolve(
      completed({
        add: [
          { kind: 'contact', value: 'kim@globex.example' },
          { kind: 'contact', value: 'Jordan Lee' },
        ],
      })
    )
  );
  const result = await rewrite(deps, 'Also share Kim and Jordan Lee');

  const request = deps.cognition.structuredCompletion.mock.calls[0]?.[0];
  expect(request).toMatchObject({
    toolset: { type: 'none' },
    output_schema: { name: 'sharing_rule_changes' },
  });
  expect(request?.prompt).toContain('acme.example');
  expect(request?.prompt).toContain('Also share Kim and Jordan Lee');
  expect(deps.storage.getContactByEmail).toHaveBeenCalledWith(
    expect.objectContaining({ email: 'kim@globex.example' })
  );
  expect(deps.storage.searchContacts).toHaveBeenCalledWith(
    expect.objectContaining({ query: 'Jordan Lee' })
  );
  expect(result._unsafeUnwrap().include).toEqual([
    { kind: 'domain', domain: 'acme.example' },
    { kind: 'contact', contact_id: 'contact-kim' },
    { kind: 'contact', contact_id: 'contact-jordan' },
  ]);
});

it('resolves a name only to records with that whole name, and a company URL by its domain', async () => {
  const deps = dependencies(
    Promise.resolve(
      completed({
        add: [
          { kind: 'contact', value: 'Dan' },
          { kind: 'company', value: 'https://www.globex.example/about' },
        ],
      })
    )
  );
  deps.storage.searchContacts.mockResolvedValue(
    ok({ contacts: [contact('contact-jordan', 'Jordan Danforth')] })
  );
  const result = await rewrite(deps, 'Share Dan and Globex');
  expect(result._unsafeUnwrapErr()).toEqual({
    kind: 'not_found',
    rule: 'contact',
    value: 'Dan',
  });

  const company = dependencies(
    Promise.resolve(
      completed({
        add: [{ kind: 'company', value: 'https://www.globex.example/about' }],
      })
    )
  );
  company.storage.getCompanyByDomain.mockResolvedValue(
    ok({
      company: {
        id: 'company-globex',
        name: 'Globex',
        teamId: 'team-1',
        contacts: [],
        domains: [],
        emailSync: true,
        hidden: false,
        createdAt: '2026-12-01T00:00:00Z',
        updatedAt: '2026-12-01T00:00:00Z',
      },
    })
  );
  expect(
    (await rewrite(company, 'Share Globex'))._unsafeUnwrap().include
  ).toContainEqual({ kind: 'company', company_id: 'company-globex' });
  expect(company.storage.getCompanyByDomain).toHaveBeenCalledWith(
    expect.objectContaining({ domain: 'globex.example' })
  );
});

it('looks a dotted company name up by name when no company has it as a domain', async () => {
  const deps = dependencies(
    Promise.resolve(completed({ add: [{ kind: 'company', value: 'J.Crew' }] }))
  );
  deps.findCompanies.mockResolvedValue(
    ok([crmCompany('company-jcrew', 'J.Crew')])
  );
  const result = await rewrite(deps, 'Share J.Crew');
  expect(result._unsafeUnwrap().include).toContainEqual({
    kind: 'company',
    company_id: 'company-jcrew',
  });
});

it('finds a thread only among the threads of the mailbox the rules are for', async () => {
  const deps = dependencies(
    Promise.resolve(
      completed({
        add: [{ kind: 'thread', value: 'subject:"Renewal terms"' }],
      })
    )
  );
  deps.search.search.mockResolvedValue(
    ok({
      results: [
        emailResult('thread-other-inbox', 'link-2'),
        emailResult('thread-renewal', 'link-1'),
      ],
    })
  );
  const result = await rewrite(deps, 'Share the renewal terms thread');

  expect(deps.search.search.mock.calls[0]?.[0].request.filters).toMatchObject({
    email_filters: { link_ids: ['link-1'] },
  });
  expect(result._unsafeUnwrap().include).toContainEqual({
    kind: 'thread',
    thread_id: 'thread-renewal',
  });
});

it('opens the usage-limit dialog with its reason, and reports other failures as unavailable', async () => {
  const limited = dependencies(
    Promise.resolve(
      err([
        {
          code: 'AI_USAGE_LIMIT' as const,
          reason: 'ai_free_allowance_exhausted' as const,
          message: 'limit',
        },
      ])
    )
  );
  const limit = useAiUsageLimitState();
  limit.hideUsageLimit();
  expect((await rewrite(limited, 'Share Kim'))._unsafeUnwrapErr()).toEqual({
    kind: 'usage_limit',
  });
  expect(limit.usageLimitOpen()).toBe(true);
  expect(limit.usageLimitCode()).toBe('ai_free_allowance_exhausted');
  limit.hideUsageLimit();

  const failed = dependencies(
    Promise.resolve(err([{ code: 'HTTP_ERROR' as const, message: 'down' }]))
  );
  expect((await rewrite(failed, 'Share Kim'))._unsafeUnwrapErr()).toEqual({
    kind: 'unavailable',
  });
});

it('treats a reply outside the schema as unreadable', async () => {
  const deps = dependencies(
    Promise.resolve(
      completedWith({ rules: [{ kind: 'domain', domain: 'globex.example' }] })
    )
  );
  expect((await rewrite(deps, 'Share Globex'))._unsafeUnwrapErr()).toEqual({
    kind: 'unreadable',
  });
});
