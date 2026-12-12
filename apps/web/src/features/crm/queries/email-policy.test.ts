import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { NOOP_SPAN } from '@macro-inc/observability';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import type { PreviewItem } from '@queries/preview';
import { crmEmailPolicyClient } from '@service-storage/crm-email-policy';
import { QueryClient } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';
import { createEmailPolicySource, createThreadRuleName } from './email-policy';
import type { RuleRewriteDependencies } from './email-rule-rewrite';
import { crmKeys } from './keys';

function rewriteDependencies() {
  return {
    storage: {
      searchContacts:
        vi.fn<RuleRewriteDependencies['storage']['searchContacts']>(),
      getContactByEmail:
        vi.fn<RuleRewriteDependencies['storage']['getContactByEmail']>(),
      getCompanyByDomain:
        vi.fn<RuleRewriteDependencies['storage']['getCompanyByDomain']>(),
    },
    search: { search: vi.fn<RuleRewriteDependencies['search']['search']>() },
    cognition: {
      structuredCompletion:
        vi.fn<RuleRewriteDependencies['cognition']['structuredCompletion']>(),
    },
    findCompanies: vi.fn<RuleRewriteDependencies['findCompanies']>(),
  } satisfies RuleRewriteDependencies;
}

const graphql = vi.hoisted(() => vi.fn());
const fullPreview = vi.hoisted(() => vi.fn());
vi.mock('@queries/preview/graphql', () => ({
  createGraphqlItemPreviewQuery: graphql,
}));
vi.mock('@queries/preview', () => ({ useItemRawName: fullPreview }));

it('keeps unavailable thread labels empty without loading the full thread', () => {
  createRoot((dispose) => {
    const [data, setData] = createSignal<PreviewItem>();
    graphql.mockReturnValue({ data, shouldFallback: () => true });
    const name = createThreadRuleName('thread');
    expect(name()).toBeUndefined();
    setData({ id: 'thread', type: 'email', loading: true });
    expect(name()).toBeUndefined();
    setData({
      id: 'thread',
      type: 'email',
      access: 'access',
      loading: false,
      name: 'Example conversation',
      rawName: 'Example conversation',
    });
    expect(name()).toBe('Example conversation');
    setData({
      id: 'thread',
      type: 'email',
      access: 'no_access',
      loading: false,
    });
    expect(name()).toBeUndefined();
    expect(fullPreview).not.toHaveBeenCalled();
    dispose();
  });
});

it.each(['response', 'cancellation'] as const)(
  'keeps preview success without caching content retired during %s',
  async (phase) => {
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'viewer',
      authenticated: true,
    });
    const client = new QueryClient();
    const pending =
      Promise.withResolvers<
        Awaited<ReturnType<typeof crmEmailPolicyClient.startPreview>>
      >();
    const started = Promise.withResolvers<void>();
    const canceled = Promise.withResolvers<void>();
    const cancel = Promise.withResolvers<void>();
    const policy = {
      ...crmEmailPolicyClient,
      get: vi.fn<typeof crmEmailPolicyClient.get>().mockResolvedValue(
        ok({
          authoring_available: true,
          enabled: false,
          mode: 'all',
          owner_kind: 'member',
          effect: '',
        })
      ),
      startPreview: vi
        .fn<typeof crmEmailPolicyClient.startPreview>()
        .mockImplementation(() => {
          started.resolve();
          return pending.promise;
        }),
    };
    const source = createRoot((dispose) => ({
      value: createEmailPolicySource(
        {
          client,
          policy,
          feedback: { success: vi.fn(), failure: vi.fn() },
          rewrite: rewriteDependencies(),
        },
        () => 'team',
        () => 'viewer'
      ),
      dispose,
    }));
    const spy = vi.spyOn(client, 'cancelQueries').mockImplementation(() => {
      canceled.resolve();
      return phase === 'cancellation' ? cancel.promise : Promise.resolve();
    });
    try {
      const attempt = source.value.startPreview({
        if_policy: { kind: 'legacy', fingerprint: 'observed' },
        if_preview_id: null,
        rules: { schema_version: 1, include: [] },
      });
      await started.promise;
      if (phase === 'response')
        await cacheSessionGeneration.transition(async () => {});
      pending.resolve(
        ok({
          preview_id: 'stale',
          context_id: 'context',
          status: 'complete',
          created_at: '2026-01-01T00:00:00Z',
          expires_at: '2026-01-01T00:05:00Z',
          scanned_threads: 1,
          counts: {
            current: 1,
            proposed: 1,
            added: 0,
            removed: 0,
            retained: 1,
            denied: 0,
          },
        })
      );
      if (phase === 'cancellation') {
        await canceled.promise;
        await cacheSessionGeneration.transition(async () => {});
        cancel.resolve();
      }
      const result = await attempt;
      expect(result.isOk()).toBe(true);
      expect(policy.startPreview).toHaveBeenCalledOnce();
      expect(
        client.getQueryData(
          crmKeys.emailPolicyPreview(source.value.scope()).queryKey
        )
      ).toBeUndefined();
    } finally {
      source.dispose();
      spy.mockRestore();
      client.clear();
      queryClient.clear();
    }
  }
);

it('scopes cache keys and forwards link_id across all policy operations when targeting another mailbox', async () => {
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: 'viewer',
    authenticated: true,
  });
  const client = new QueryClient();
  const [linkId, setLinkId] = createSignal<string | undefined>(
    'link-secondary'
  );
  const policy = {
    get: vi.fn<typeof crmEmailPolicyClient.get>().mockResolvedValue(
      ok({
        authoring_available: true,
        enabled: true,
        mode: 'selected' as const,
        owner_kind: 'member' as const,
        link_id: 'link-secondary',
        effect: '',
      })
    ),
    validate: vi.fn<typeof crmEmailPolicyClient.validate>().mockResolvedValue(
      ok({
        rules: { schema_version: 1, include: [] },
        effect: '',
        broad_rule_indices: [],
        inactive_rule_indices: [],
      })
    ),
    replace: vi.fn<typeof crmEmailPolicyClient.replace>().mockResolvedValue(
      ok({
        audit_event_id: 'evt-1',
        effect: '',
        enabled: true,
        mode: 'all' as const,
        replayed: false,
        token: { kind: 'legacy' as const, fingerprint: 'next' },
      })
    ),
    preview: vi
      .fn<typeof crmEmailPolicyClient.preview>()
      .mockResolvedValue(ok(null)),
    correspondents: vi
      .fn<typeof crmEmailPolicyClient.correspondents>()
      .mockResolvedValue(
        ok({
          domains: [],
          link_id: 'link-secondary',
          since: '2026-01-01T00:00:00Z',
          total_domains: 0,
          internal_domains: [],
        })
      ),
    startPreview: vi
      .fn<typeof crmEmailPolicyClient.startPreview>()
      .mockResolvedValue(
        ok({
          preview_id: 'prev-1',
          context_id: 'ctx-1',
          status: 'pending' as const,
          created_at: '2026-01-01T00:00:00Z',
          expires_at: '2026-01-01T00:05:00Z',
          scanned_threads: 0,
          counts: {
            current: 0,
            proposed: 0,
            added: 0,
            removed: 0,
            retained: 0,
            denied: 0,
          },
        })
      ),
    cancelPreview: vi
      .fn<typeof crmEmailPolicyClient.cancelPreview>()
      .mockResolvedValue(ok(undefined)),
    history: vi
      .fn<typeof crmEmailPolicyClient.history>()
      .mockResolvedValue(ok({ events: [], next_cursor: null })),
    revision: vi
      .fn<typeof crmEmailPolicyClient.revision>()
      .mockResolvedValue(ok(null)),
  };
  const rewrite = rewriteDependencies();
  rewrite.cognition.structuredCompletion.mockResolvedValue(
    ok({
      outcome: {
        status: 'completed',
        result: {
          remove_all: false,
          remove: [],
          add: [{ kind: 'thread', value: 'subject:"Renewal terms"' }],
          unresolved: '',
        },
      },
      toolActivity: [],
    })
  );
  rewrite.search.search.mockResolvedValue(ok({ results: [] }));
  const source = createRoot((dispose) => {
    const value = createEmailPolicySource(
      {
        client,
        policy,
        feedback: { success: vi.fn(), failure: vi.fn() },
        rewrite,
      },
      () => 'team',
      () => 'viewer',
      linkId
    );
    return {
      value,
      correspondents: value.createCorrespondents(() => true),
      dispose,
    };
  });
  try {
    const secondaryScope = source.value.scope();
    await vi.waitFor(() => expect(source.correspondents.isSuccess).toBe(true));
    await source.value.read();
    await source.value.validate('{"schema_version":1,"include":[]}');
    await source.value.change({
      change: { action: 'enable_all' },
      if_policy: { kind: 'legacy', fingerprint: 'obs' },
      request_id: '00000000-0000-4000-8000-000000000099',
    });
    await source.value.preview();
    await source.value.startPreview({
      if_policy: { kind: 'legacy', fingerprint: 'obs' },
      if_preview_id: null,
      rules: { schema_version: 1, include: [] },
    });
    await source.value.cancelPreview('prev-1');
    await source.value.history('evt-0');
    await source.value.revision(3);
    await source.value.rewrite({
      instruction: 'Also share the renewal thread',
      rules: { schema_version: 1, include: [] },
      parent: NOOP_SPAN,
    });

    expect(policy.get).toHaveBeenCalledWith(
      expect.any(AbortSignal),
      'link-secondary'
    );
    expect(policy.validate).toHaveBeenCalledWith(
      '{"schema_version":1,"include":[]}',
      expect.any(AbortSignal),
      'link-secondary'
    );
    expect(policy.replace).toHaveBeenCalledWith(
      expect.objectContaining({ link_id: 'link-secondary' })
    );
    expect(policy.preview).toHaveBeenCalledWith(
      expect.any(AbortSignal),
      'link-secondary'
    );
    expect(policy.correspondents).toHaveBeenCalledWith(
      expect.any(AbortSignal),
      'link-secondary'
    );
    expect(policy.startPreview).toHaveBeenCalledWith(
      expect.objectContaining({ link_id: 'link-secondary' }),
      expect.any(AbortSignal)
    );
    expect(policy.cancelPreview).toHaveBeenCalledWith(
      'prev-1',
      expect.any(AbortSignal),
      'link-secondary'
    );
    expect(policy.history).toHaveBeenCalledWith(
      'evt-0',
      expect.any(AbortSignal),
      'link-secondary'
    );
    expect(policy.revision).toHaveBeenCalledWith(
      3,
      expect.any(AbortSignal),
      'link-secondary'
    );
    expect(
      rewrite.search.search.mock.calls[0]?.[0].request.filters?.email_filters
        ?.link_ids
    ).toEqual(['link-secondary']);

    setLinkId('link-shared');
    expect(source.value.scope()).not.toBe(secondaryScope);
  } finally {
    source.dispose();
    client.clear();
    queryClient.clear();
  }
});
