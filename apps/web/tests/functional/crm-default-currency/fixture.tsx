import '../../../src/index.css';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type { Pipeline } from '@app/features/crm/core/pipeline';
import { CRM_CURRENCIES } from '@app/features/crm/core/team-config';
import { crmKeys } from '@app/features/crm/queries/keys';
import { pipelineViewColumn } from '@app/features/crm/queries/pipeline-data';
import { useTeamCrmConfig } from '@app/features/crm/queries/team-config';
import { AddPipelineRecordDialog } from '@app/features/crm/views/add-pipeline-record';
import { DealsSection } from '@app/features/crm/views/crm-settings';
import { EmailSyncSection } from '@app/features/crm/views/email-sync-settings';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
  SettingsSheetContext,
} from '@app/features/settings/primitives';
import { t } from '@app/lib/i18n';
import { UserContextProvider } from '@core/context/user';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import type { ColumnDetail } from '@service-storage/generated/schemas/columnDetail';
import type { CrmTeamSettingsResponse } from '@service-storage/generated/schemas/crmTeamSettingsResponse';
import type { UpdateCrmTeamSettingsRequest } from '@service-storage/generated/schemas/updateCrmTeamSettingsRequest';
import { QueryClientProvider, useQuery } from '@tanstack/solid-query';
import { DEFAULT_THEMES } from '@theme/constants';
import { applyTheme } from '@theme/utils/themeUtils';
import { Button } from '@ui';
import { okAsync } from 'neverthrow';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';

const params = new URLSearchParams(window.location.search);
const initialSheet = params.get('sheet') === '1';
const initialAdmin = params.get('admin') !== '0';
const initialCurrency = params.get('currency') ?? 'USD';

const VIEWER_ID = 'macro|owner@example.com';
const TEAM_ID = 'team-crm-1';

type DealEntry = {
  id: string;
  company: string;
  stage: string;
  amount: string;
  currency: string;
};

function makeSelectColumn(
  id: string,
  name: string,
  labels: readonly string[]
): ColumnDetail {
  return {
    sql_name: name,
    writable: true,
    shared_outside_database: false,
    column: {
      id,
      table_id: 'deals-table',
      property_definition_id: `def-${id}`,
      position: 'a0',
      config: null,
      display_name: null,
      infer_type: false,
    },
    definition: {
      definition: {
        id: `def-${id}`,
        display_name: name,
        data_type: 'SELECT_STRING',
        specific_entity_type: null,
        is_multi_select: false,
        is_system: false,
        is_metadata: false,
        owner: { scope: 'database', database_id: 'deals-db' },
        created_at: '2026-10-01T00:00:00Z',
        updated_at: '2026-10-01T00:00:00Z',
      },
      property_options: labels.map((label, index) => ({
        id: `${id}-opt-${label}`,
        property_definition_id: `def-${id}`,
        value: { type: 'string', value: label },
        color: null,
        display_order: index,
        created_at: '2026-10-01T00:00:00Z',
        updated_at: '2026-10-01T00:00:00Z',
      })),
    },
  };
}

const TABLE_COLUMNS: ColumnDetail[] = [
  {
    sql_name: 'Company',
    writable: true,
    shared_outside_database: false,
    column: {
      id: 'company',
      table_id: 'deals-table',
      property_definition_id: 'def-company',
      position: 'a0',
      config: null,
      display_name: null,
      infer_type: false,
    },
    definition: {
      definition: {
        id: 'def-company',
        display_name: 'Company',
        data_type: 'ENTITY',
        specific_entity_type: 'COMPANY',
        is_multi_select: false,
        is_system: false,
        is_metadata: false,
        owner: { scope: 'database', database_id: 'deals-db' },
        created_at: '2026-10-01T00:00:00Z',
        updated_at: '2026-10-01T00:00:00Z',
      },
      property_options: [],
    },
  },
  makeSelectColumn('stage', 'Stage', ['Lead', 'Qualified', 'Proposal']),
  makeSelectColumn('outcome', 'Outcome', ['Open', 'Won', 'Lost']),
  {
    sql_name: 'Revenue',
    writable: true,
    shared_outside_database: false,
    column: {
      id: 'revenue',
      table_id: 'deals-table',
      property_definition_id: 'def-revenue',
      position: 'a3',
      config: null,
      display_name: null,
      infer_type: false,
    },
    definition: {
      definition: {
        id: 'def-revenue',
        display_name: 'Revenue',
        data_type: 'NUMBER',
        specific_entity_type: null,
        is_multi_select: false,
        is_system: false,
        is_metadata: false,
        owner: { scope: 'database', database_id: 'deals-db' },
        created_at: '2026-10-01T00:00:00Z',
        updated_at: '2026-10-01T00:00:00Z',
      },
      property_options: [],
    },
  },
  makeSelectColumn('revenue_currency', 'Revenue currency', CRM_CURRENCIES),
];

queryClient.setDefaultOptions({
  queries: { retry: false, staleTime: 60_000 },
});

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  email: 'owner@example.com',
  authenticated: true,
});

function CrmDefaultCurrencyFixture() {
  const [inSheet] = createSignal(initialSheet);
  const [isAdmin] = createSignal(initialAdmin);
  const [addingDeal, setAddingDeal] = createSignal(false);
  const [savedPatches, setSavedPatches] = createSignal<string[]>([]);
  const [deals, setDeals] = createSignal<DealEntry[]>([
    {
      id: 'deal-existing-usd',
      company: 'Northwind Traders',
      stage: 'Qualified',
      amount: '12,000',
      currency: 'USD',
    },
  ]);

  let serverSettings: CrmTeamSettingsResponse & { default_currency: string } = {
    edit_stages_role: 'admin',
    move_closed_deals_role: 'admin',
    delete_records_role: 'admin',
    legacy_stage_ids: {},
    team_views: [],
    default_team_view_id: null,
    exclude_personal_emails: true,
    default_currency: initialCurrency,
  };

  const storage = {
    getCrmTeamSettings: () => okAsync({ ...serverSettings }),
    updateCrmTeamSettings: (
      body: UpdateCrmTeamSettingsRequest & { default_currency?: string }
    ) => {
      serverSettings = {
        ...serverSettings,
        ...(body.exclude_personal_emails !== undefined &&
        body.exclude_personal_emails !== null
          ? { exclude_personal_emails: body.exclude_personal_emails }
          : {}),
        ...(body.default_currency !== undefined &&
        body.default_currency !== null
          ? { default_currency: body.default_currency }
          : {}),
      };
      if (body.default_currency) {
        setSavedPatches((prev) => [...prev, String(body.default_currency)]);
      }
      return okAsync({ ...serverSettings });
    },
    listCrmPipelines: () =>
      okAsync([
        {
          id: 'pipeline-sales',
          databaseId: 'deals-db',
          tableId: 'deals-table',
          primaryColumnId: 'company',
          name: 'Sales pipeline',
          userId: VIEWER_ID,
          teamId: TEAM_ID,
          recordType: 'company' as const,
          sharing: 'team' as const,
          grant: 'owner' as const,
          createdAt: '2026-10-01T00:00:00Z',
          trashedAt: null,
          defaultCurrency: serverSettings.default_currency,
          commercialFields: {
            outcome: 'outcome',
            money: [{ amount: 'revenue', currency: 'revenue_currency' }],
          },
        } satisfies Pipeline,
      ]),
  };

  const pipelinesQuery = useQuery(
    () => ({
      queryKey: crmKeys.pipelines(TEAM_ID).queryKey,
      queryFn: async () => {
        const res = await storage.listCrmPipelines();
        if (res.isErr()) throw new Error('failed to load pipelines');
        return res.value;
      },
    }),
    () => queryClient
  );

  const activePipeline = createMemo<Pipeline>(
    () =>
      pipelinesQuery.data?.[0] ?? {
        id: 'pipeline-sales',
        databaseId: 'deals-db',
        tableId: 'deals-table',
        primaryColumnId: 'company',
        name: 'Sales pipeline',
        userId: VIEWER_ID,
        teamId: TEAM_ID,
        recordType: 'company',
        sharing: 'team',
        grant: 'owner',
        createdAt: '2026-10-01T00:00:00Z',
        trashedAt: null,
        defaultCurrency: serverSettings.default_currency,
        commercialFields: {
          outcome: 'outcome',
          money: [{ amount: 'revenue', currency: 'revenue_currency' }],
        },
      }
  );

  const viewColumns = createMemo(() => {
    const pipeline = activePipeline();
    return TABLE_COLUMNS.map((col) => pipelineViewColumn(col, pipeline));
  });

  const crmContext = {
    isTeamAdmin: () => isAdmin,
    createTeamConfigSource: () =>
      useTeamCrmConfig({
        client: queryClient,
        storage: storage as unknown as Parameters<
          typeof useTeamCrmConfig
        >[0]['storage'],
        feedback: { success: () => {}, failure: () => {} },
      }),
    createCompany: () => ({
      isPending: false,
      mutateAsync: async ({ name }: { name: string }) => ({
        id: `company-${name.toLowerCase().replace(/\s+/g, '-')}`,
      }),
    }),
    createContact: () => ({
      isPending: false,
      mutateAsync: async () => ({ id: 'contact-new' }),
    }),
    createCompanySuggestions: () => ({
      companies: () => [
        {
          id: 'company-maple',
          name: 'Maple Robotics',
          domains: [{ domain: 'maplerobotics.example' }],
        },
      ],
      isLoading: () => false,
    }),
  } as unknown as CrmContext;

  const content = () => (
    <div
      class="h-screen w-screen overflow-y-auto bg-panel text-ink"
      data-saved-currencies={savedPatches().join(',')}
    >
      <SettingsPage
        title="CRM"
        description={t('crm.policySettingsDescription')}
      >
        <DealsSection />
        <EmailSyncSection />
        <SettingsSection title="Sales pipeline preview">
          <SettingsCard>
            <SettingsRow
              stackOnNarrow
              label="Pipeline deals"
              description="Verify new deals pick up the team default while existing deals keep theirs."
            >
              <Button
                variant="primary"
                size="sm"
                onClick={() => setAddingDeal(true)}
              >
                New deal
              </Button>
            </SettingsRow>
            <For each={deals()}>
              {(deal) => (
                <div
                  class="flex items-center justify-between gap-3 px-4 py-3 text-sm"
                  data-deal-row={deal.company}
                >
                  <div class="min-w-0">
                    <div class="truncate font-medium text-ink">
                      {deal.company}
                    </div>
                    <div class="text-xs text-ink-muted">{deal.stage}</div>
                  </div>
                  <div
                    class="shrink-0 font-mono text-sm text-ink"
                    data-deal-money={`${deal.currency} ${deal.amount}`}
                  >
                    {deal.currency} {deal.amount}
                  </div>
                </div>
              )}
            </For>
          </SettingsCard>
        </SettingsSection>
      </SettingsPage>

      <Show when={addingDeal()}>
        <AddPipelineRecordDialog
          pipeline={{ name: 'Sales pipeline', recordType: 'company' }}
          columns={viewColumns()}
          initialValues={{ stage: 'Lead' }}
          record={{
            id: 'company-maple',
            name: 'Maple Robotics',
            detail: 'maplerobotics.example',
          }}
          renderTextEditor={() => null}
          renderTextValue={(value) => <span>{value}</span>}
          renderLinkValue={(url) => <span>{url}</span>}
          renderMentionPicker={() => null}
          renderMentionValue={(id) => <span>{id}</span>}
          onClose={() => setAddingDeal(false)}
          onCreate={async (creation) => {
            const values = creation.values ?? {};
            const amount =
              values.revenue !== undefined && values.revenue !== null
                ? Number(values.revenue).toLocaleString('en-US')
                : '25,000';
            const currency = String(values.revenue_currency ?? 'USD');
            setDeals((prev) => [
              ...prev,
              {
                id: `deal-${prev.length + 1}`,
                company: 'Maple Robotics',
                stage: String(values.stage ?? 'Lead'),
                amount,
                currency,
              },
            ]);
            return true;
          }}
        />
      </Show>
    </div>
  );

  return (
    <CrmProvider value={crmContext}>
      {inSheet() ? (
        <SettingsSheetContext.Provider value={true}>
          {content()}
        </SettingsSheetContext.Provider>
      ) : (
        content()
      )}
    </CrmProvider>
  );
}

const root = document.getElementById('root');
if (root) {
  document.documentElement.setAttribute(
    'data-touch-device',
    String(initialSheet)
  );
  const darkTheme =
    DEFAULT_THEMES.find((theme) => theme.mode === 'dark') ?? DEFAULT_THEMES[0];
  applyTheme(darkTheme.id);
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <UserContextProvider>
          <CrmDefaultCurrencyFixture />
        </UserContextProvider>
      </QueryClientProvider>
    ),
    root
  );
}
