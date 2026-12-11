import { fireAndForget } from '@core/util/fireAndForget';
import { createMemo, createSignal } from 'solid-js';
import type { CompanySearch } from '../components/company-select';
import { useCompanySearch } from './use-crm';

/**
 * The search service's companies for what a company picker's field holds,
 * beyond the ones Quick Access keeps, as the merge dialog searches them.
 */
export function useCompanySelectSearch(): CompanySearch {
  const [text, setText] = createSignal('');
  const server = useCompanySearch(text);
  const companies = createMemo(() =>
    server.companies().map((company) => ({
      id: company.id,
      name: company.name,
      domain: company.domains[0]?.domain,
    }))
  );
  return {
    onSearch: setText,
    companies,
    loading: server.isLoading,
    // A failure answers an earlier search until the new one settles.
    failed: () => !server.isLoading() && server.error() !== undefined,
    retry: () => fireAndForget(server.retry(), 'crm'),
  };
}
