import { isCrmCompanyEntity } from '@entity';
import type { BaseListEntityProps } from '@entity/composed/list-entity/shared';
import { companyRowDetail } from '../core/company';
import { CompanyGridLayout } from './company-grid-layout';
import { CrmListRow } from './record-row';

/** Customers-list row: the company, its domain and its last interaction. */
export function CompanyListEntity(props: BaseListEntityProps) {
  return (
    <CrmListRow
      {...props}
      layout={CompanyGridLayout}
      narrowDetail={
        isCrmCompanyEntity(props.entity)
          ? companyRowDetail(props.entity)
          : undefined
      }
    />
  );
}
