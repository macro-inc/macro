import type { SystemSortOption } from '@app/features/next-soup/soup-view/sort-options';
import ArrowDownIcon from '@icon/system/regular/arrow-down.svg';
import { cn } from '@ui/utils/classname';
import { useCrmWorkspace } from '../context/workspace-context';

/**
 * A CRM list column label that sorts the list: the first click sorts by it,
 * the next reverses it. The arrow points down for the sort's own order
 * (newest first, A to Z) and up once reversed.
 */
export function CrmSortHeader(props: {
  sortId: SystemSortOption;
  label: string;
  align: 'start' | 'end';
  title?: string;
}) {
  const { soup } = useCrmWorkspace();
  const active = () => soup.sort.active()[0]?.id === props.sortId;
  const reversed = () => active() && soup.sort.active()[0]?.reversed === true;
  const sort = () =>
    active() ? soup.sort.flip(props.sortId) : soup.sort.setAll([props.sortId]);

  return (
    <button
      type="button"
      onClick={sort}
      title={props.title}
      class={cn(
        'flex items-center gap-1 min-w-0 h-full',
        props.align === 'end' && 'w-full justify-end',
        'hover:text-ink transition-colors',
        active() && 'text-ink'
      )}
    >
      <span class="truncate">{props.label}</span>
      <ArrowDownIcon
        class={cn(
          'size-3 shrink-0 transition-transform',
          active() ? 'text-ink' : 'text-ink-extra-muted',
          reversed() && 'rotate-180'
        )}
      />
    </button>
  );
}
