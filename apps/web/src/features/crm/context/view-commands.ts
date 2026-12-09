import type { CrmViewConfig } from '../core/saved-view';
export type CrmViewCommands = {
  setActiveTab(value: string): void;
  replaceFilters(value: CrmViewConfig['filters']): void;
  replacePredicates(value: NonNullable<CrmViewConfig['clientFilters']>): void;
  setSearchText(value: string): void;
  setSort(value: NonNullable<CrmViewConfig['sort']>): void;
};
