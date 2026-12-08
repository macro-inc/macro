import { t } from '@app/lib/i18n';
import { BaseTool } from '@core/component/AI/component/tool/BaseTool';
import { createToolRenderer } from '@core/component/AI/component/tool/ToolRenderer';
import { ItemPreview } from '@core/component/ItemPreview';
import Buildings from '@icon/system/regular/buildings.svg';
import GitMergeIcon from '@icon/system/regular/git-merge.svg';
import Globe from '@icon/system/regular/globe.svg';
import UserPlus from '@icon/system/regular/user-plus.svg';
import { queryClient } from '@queries/client';
import { refreshActiveGraphqlPreviewQueries } from '@queries/preview/active-queries';
import { Skeleton } from '@ui/components/Skeleton';
import { Show, Suspense } from 'solid-js';
import {
  GetCompanyToolResponse,
  ListCompaniesToolResponse,
  pluralize,
} from './components/tool-companies';
import {
  invalidateCrmCreateQueries,
  refreshCrmCompanyEditLists,
} from './queries/create-refresh';
import { crmKeys } from './queries/keys';
import { refreshAfterMerge } from './queries/merges';

const listCompaniesHandler = createToolRenderer({
  name: 'ListCompanies',
  render: (ctx) => {
    const companies = () => ctx.response?.data.companies ?? [];
    const statusText = () => {
      if (!ctx.response) return undefined;
      if (companies().length === 0) return 'No results';
      return pluralize(companies().length, 'company', 'companies');
    };

    return (
      <BaseTool
        icon={Buildings}
        renderContext={ctx.renderContext}
        type="call"
        response={
          ctx.response ? (
            <ListCompaniesToolResponse {...ctx.response.data} />
          ) : undefined
        }
      >
        <div class="flex min-w-0 flex-1 items-center justify-between gap-3 overflow-hidden">
          <span class="min-w-0 truncate">
            List CRM companies
            <Show when={ctx.tool.data.search}>
              {(search) => <> matching "{search()}"</>}
            </Show>
          </span>
          <Show when={statusText()}>
            {(text) => (
              <span class="shrink-0 whitespace-nowrap text-xs text-ink-extra-muted">
                {text()}
              </span>
            )}
          </Show>
        </div>
      </BaseTool>
    );
  },
});

const getCompanyHandler = createToolRenderer({
  name: 'GetCompany',
  render: (ctx) => {
    const statusText = () => ctx.response?.data.domains[0];

    return (
      <BaseTool
        icon={Buildings}
        renderContext={ctx.renderContext}
        type="call"
        response={
          ctx.response ? (
            <GetCompanyToolResponse {...ctx.response.data} />
          ) : undefined
        }
      >
        <div class="flex min-w-0 flex-1 items-center justify-between gap-3 overflow-hidden">
          <span class="min-w-0 truncate">
            Read CRM company
            <Show when={ctx.response?.data.name}>
              {(name) => <> {name()}</>}
            </Show>
          </span>
          <Show when={statusText()}>
            {(text) => (
              <span class="shrink-0 whitespace-nowrap text-xs text-ink-extra-muted">
                {text()}
              </span>
            )}
          </Show>
        </div>
      </BaseTool>
    );
  },
});

function CompanyPreview(props: { companyId: string }) {
  return (
    <Suspense fallback={<Skeleton.Chip label="Loading company" />}>
      <ItemPreview
        class="inline-flex align-middle ring-0"
        id={props.companyId}
        type="crm_company"
      />
    </Suspense>
  );
}

const createCompanyHandler = createToolRenderer({
  name: 'CreateCompany',
  render: (ctx) => (
    <BaseTool icon={Buildings} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        <Show
          when={ctx.response?.data.companyId}
          fallback={
            <>
              Add CRM company <span class="text-ink">{ctx.tool.data.name}</span>
              <Show when={ctx.tool.data.domain}>
                {(domain) => <> ({domain()})</>}
              </Show>
            </>
          }
        >
          {(companyId) => (
            <>
              Added CRM company <CompanyPreview companyId={companyId()} />
            </>
          )}
        </Show>
      </div>
    </BaseTool>
  ),
});

const setCompanyLogoHandler = createToolRenderer({
  name: 'SetCompanyLogo',
  handleResponse: (ctx) =>
    Promise.all([
      queryClient.invalidateQueries({
        queryKey: crmKeys.company(ctx.tool.data.companyId).queryKey,
      }),
      invalidateCrmCreateQueries(queryClient, 'company'),
      refreshCrmCompanyEditLists(false),
      refreshActiveGraphqlPreviewQueries(),
    ]).then(() => undefined),
  render: (ctx) => (
    <BaseTool icon={Buildings} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        {ctx.response ? t('crmRecord.logoUpdated') : t('crmRecord.changeLogo')}{' '}
        <CompanyPreview companyId={ctx.tool.data.companyId} />
      </div>
    </BaseTool>
  ),
});

const addCompanyDomainHandler = createToolRenderer({
  name: 'AddCompanyDomain',
  render: (ctx) => (
    <BaseTool icon={Globe} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        {ctx.response ? 'Added' : 'Add'} domain{' '}
        <span class="text-ink">{ctx.tool.data.domain}</span> to{' '}
        <CompanyPreview companyId={ctx.tool.data.companyId} />
      </div>
    </BaseTool>
  ),
});

const removeCompanyDomainHandler = createToolRenderer({
  name: 'RemoveCompanyDomain',
  render: (ctx) => (
    <BaseTool icon={Globe} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        {ctx.response ? 'Removed' : 'Remove'} domain{' '}
        <span class="text-ink">{ctx.tool.data.domain}</span> from{' '}
        <CompanyPreview companyId={ctx.tool.data.companyId} />
      </div>
    </BaseTool>
  ),
});

const previewMergeHandler = createToolRenderer({
  name: 'PreviewMerge',
  render: (ctx) => (
    <BaseTool icon={GitMergeIcon} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        {ctx.response ? 'Reviewed' : 'Review'} merging{' '}
        {pluralize(ctx.tool.data.sourceIds.length, 'company', 'companies')} into{' '}
        <CompanyPreview companyId={ctx.tool.data.survivorId} />
      </div>
    </BaseTool>
  ),
});

const mergeRecordsHandler = createToolRenderer({
  name: 'MergeRecords',
  handleResponse: (ctx) =>
    refreshAfterMerge(queryClient, {
      companies: ctx.tool.data.mergedIds,
      // People merged with the companies, when they shared an address.
      contacts: (ctx.tool.data.peopleMerges ?? []).flatMap(
        (merge) => merge.mergedIds
      ),
    }),
  render: (ctx) => (
    <BaseTool icon={GitMergeIcon} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        {ctx.response ? 'Merged' : 'Merge'}{' '}
        {pluralize(ctx.tool.data.sourceIds.length, 'company', 'companies')} into{' '}
        <CompanyPreview companyId={ctx.tool.data.survivorId} />
      </div>
    </BaseTool>
  ),
});

const createContactHandler = createToolRenderer({
  name: 'CreateContact',
  render: (ctx) => (
    <BaseTool icon={UserPlus} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        {ctx.response ? 'Added' : 'Add'} contact{' '}
        <span class="text-ink">{ctx.tool.data.name}</span>
        <Show when={ctx.tool.data.email}>{(email) => <> ({email()})</>}</Show>
        <Show when={ctx.tool.data.companyId}>
          {(companyId) => (
            <>
              {' '}
              to <CompanyPreview companyId={companyId()} />
            </>
          )}
        </Show>
      </div>
    </BaseTool>
  ),
});

export {
  addCompanyDomainHandler,
  createCompanyHandler,
  createContactHandler,
  getCompanyHandler,
  listCompaniesHandler,
  mergeRecordsHandler,
  previewMergeHandler,
  removeCompanyDomainHandler,
  setCompanyLogoHandler,
};
