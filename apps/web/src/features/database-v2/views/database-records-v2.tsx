import { cn } from '@ui/utils/classname';
import type { DatabaseRecordsBindings } from '../../database/context/records-bindings';

export type DatabaseRecordsV2Props = DatabaseRecordsBindings & {
  /** Host framing for the records area. */
  contentClass?: string;
};

/** The redesigned records area. Empty until the v2 table is built. */
export function DatabaseRecordsV2(props: DatabaseRecordsV2Props) {
  return (
    <div
      class={cn(
        'dbv2-records flex min-h-0 flex-1 flex-col',
        props.contentClass
      )}
    />
  );
}
