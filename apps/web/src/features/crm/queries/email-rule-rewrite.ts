import { QUERY_FILTERS_BASE } from '@app/features/next-soup/filters/query-filters';
import { handleAiUsageLimitError } from '@app/features/paywall/ai-usage-limit-handling';
import { FREE_DEFAULT_MODEL } from '@core/component/AI/constant/model';
import type { ResultError } from '@core/util/result';
import type { Span } from '@macro-inc/observability';
import type { cognitionApiServiceClient } from '@service-cognition/client';
import type { StructuredCompletionRequest } from '@service-cognition/generated/schemas/structuredCompletionRequest';
import type { searchClient } from '@service-search/client';
import type { storageServiceClient } from '@service-storage/client';
import { err, ok, type Result } from 'neverthrow';
import type { EmailRuleSet } from '../core/email-policy';
import {
  applyRuleRewrite,
  isEmailAddress,
  namesMatch,
  parseRuleRewriteReply,
  type RecordLookup,
  type RecordRuleKind,
  RULE_REWRITE_INSTRUCTIONS,
  type RuleRecord,
  type RuleRewriteError,
  ruleRewriteOutputSchema,
  ruleRewritePrompt,
} from '../core/email-rule-rewrite';
import type { findCrmCompanies } from './company-search';

/** Every plan may use it; the call counts against the person's AI allowance. */
const RULE_REWRITE_MODEL = FREE_DEFAULT_MODEL;
const LOOKUP_LIMIT = 20;
const DOMAIN = /^[^\s@]+\.[^\s@]+$/;

export type RuleRewriteDependencies = {
  storage: Pick<
    typeof storageServiceClient,
    'searchContacts' | 'getContactByEmail' | 'getCompanyByDomain'
  >;
  search: Pick<typeof searchClient, 'search'>;
  cognition: Pick<typeof cognitionApiServiceClient, 'structuredCompletion'>;
  findCompanies: typeof findCrmCompanies;
};

export function ruleRewriteRequest(
  instruction: string,
  rules: EmailRuleSet
): StructuredCompletionRequest {
  return {
    model: RULE_REWRITE_MODEL,
    prompt: ruleRewritePrompt(instruction, rules),
    additional_instructions: RULE_REWRITE_INSTRUCTIONS,
    output_schema: ruleRewriteOutputSchema(),
    toolset: { type: 'none' },
    thinking: 'low',
  };
}

/** The host a company reference names, from a bare domain or a URL. */
function companyDomain(value: string): string | undefined {
  const host = value
    .trim()
    .toLowerCase()
    .replace(/^[a-z]+:\/\//, '')
    .replace(/^www\./, '')
    .split(/[/?#]/)[0];
  return host && DOMAIN.test(host) ? host : undefined;
}

async function findCompaniesByName(
  deps: RuleRewriteDependencies,
  value: string,
  signal: AbortSignal
): Promise<Result<RuleRecord[], ResultError[]>> {
  const found = await deps.findCompanies(value, signal);
  return found.map((companies) =>
    companies.flatMap((company) =>
      namesMatch(company.name, value)
        ? [{ id: company.id, name: company.name }]
        : []
    )
  );
}

async function findRecords(
  deps: RuleRewriteDependencies,
  linkId: string,
  kind: RecordRuleKind,
  value: string,
  signal: AbortSignal
): Promise<Result<RuleRecord[], ResultError[]>> {
  if (kind === 'contact' && isEmailAddress(value)) {
    const found = await deps.storage.getContactByEmail({
      email: value,
      signal,
    });
    return found.map(({ contact }) =>
      contact ? [{ id: contact.id, name: contact.name ?? undefined }] : []
    );
  }
  if (kind === 'contact') {
    const found = await deps.storage.searchContacts({
      query: value,
      limit: LOOKUP_LIMIT,
      signal,
    });
    return found.map(({ contacts }) =>
      contacts.flatMap((contact) =>
        namesMatch(contact.name ?? undefined, value)
          ? [{ id: contact.id, name: contact.name ?? undefined }]
          : []
      )
    );
  }
  const domain = kind === 'company' ? companyDomain(value) : undefined;
  if (kind === 'company' && domain) {
    const found = await deps.storage.getCompanyByDomain({ domain, signal });
    if (found.isErr()) return err(found.error);
    const { company } = found.value;
    // A dotted name ("J.Crew") reads as a domain; no company there means it
    // may still be a name.
    if (company)
      return ok([{ id: company.id, name: company.name ?? undefined }]);
    return findCompaniesByName(deps, value, signal);
  }
  if (kind === 'company') return findCompaniesByName(deps, value, signal);
  // A thread rule names a thread in the mailbox the rules are for, so only
  // its threads are searched.
  const found = await deps.search.search(
    {
      params: { cursor: null, page_size: LOOKUP_LIMIT },
      request: {
        query: value,
        match_type: 'partial',
        search_on: 'name_content',
        filters: {
          ...QUERY_FILTERS_BASE,
          email_filters: { link_ids: [linkId] },
        },
      },
    },
    { signal }
  );
  return found.map(({ results }) =>
    results.flatMap((result) =>
      result.type === 'email' && result.link_id === linkId
        ? [{ id: result.thread_id, name: result.subject ?? undefined }]
        : []
    )
  );
}

function createRecordLookup(
  deps: RuleRewriteDependencies,
  linkId: string,
  parent: Span,
  signal: AbortSignal
): RecordLookup {
  return (kind, value) =>
    parent.span('crm.email_policy.rewrite.lookup', async (span) => {
      span.setAttr('crm.rule.kind', kind);
      const found = await findRecords(deps, linkId, kind, value, signal);
      if (found.isErr()) {
        span.error('CRM rule lookup failed');
        return err('failed' as const);
      }
      span.setAttr('crm.rule.match_count', found.value.length);
      return ok(found.value);
    });
}

/**
 * The rules after Macro applies `instruction` to `rules`. Nothing is saved,
 * and the result has not been validated yet.
 */
export async function rewriteEmailRules(
  deps: RuleRewriteDependencies,
  input: {
    instruction: string;
    rules: EmailRuleSet;
    linkId: string;
    parent: Span;
    signal: AbortSignal;
  }
): Promise<Result<EmailRuleSet, RuleRewriteError>> {
  const { parent } = input;
  parent.setAttr('crm.rule.count', input.rules.include.length);
  const completion = await parent.span(
    'crm.email_policy.rewrite.model',
    async () =>
      deps.cognition.structuredCompletion(
        ruleRewriteRequest(input.instruction, input.rules)
      )
  );
  if (completion.isErr()) {
    if (handleAiUsageLimitError(completion.error))
      return err({ kind: 'usage_limit' });
    parent.error('CRM rule rewrite completion failed');
    return err({ kind: 'unavailable' });
  }

  const { outcome } = completion.value;
  const reply =
    outcome.status === 'completed'
      ? parseRuleRewriteReply(outcome.result)
      : undefined;
  if (!reply) return err({ kind: 'unreadable' });
  parent.setAttr('crm.rule.remove_count', reply.remove.length);
  parent.setAttr('crm.rule.add_count', reply.add.length);
  parent.setAttr('crm.rule.remove_all', reply.remove_all);

  const rewritten = await applyRuleRewrite(
    input.rules,
    reply,
    createRecordLookup(deps, input.linkId, parent, input.signal)
  );
  parent.setAttr(
    'crm.rule.rewrite_outcome',
    rewritten.isOk() ? 'rewritten' : rewritten.error.kind
  );
  if (rewritten.isOk())
    parent.setAttr('crm.rule.rewritten_count', rewritten.value.include.length);
  return rewritten;
}
