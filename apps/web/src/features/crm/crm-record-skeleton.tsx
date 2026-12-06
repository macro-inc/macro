import { CrmRecordSkeleton } from './components/record-skeleton';

/* Block loading skeletons: blocks reach CRM through root entry points. */

export function CompanyBlockSkeleton() {
  return <CrmRecordSkeleton label="Loading company" />;
}

export function ContactBlockSkeleton() {
  return <CrmRecordSkeleton label="Loading contact" />;
}
