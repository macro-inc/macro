import type { SystemSortOption } from '@app/features/next-soup/soup-view/sort-options';
import ArrowDownIcon from '@icon/system/regular/arrow-down.svg';
import { cn } from '@ui/utils/classname';
import { useCrmWorkspace } from '../context/workspace-context';

/**
 * A CRM list column label that sorts the list: the first click sorts by it,
 * the next reverses it. The arrow points down for the sort's own order
 * (newest first, A to Z) and up once reversed. Only the column the list is
 * sorted by shows it; another sortable column shows it on hover or keyboard
 * focus.
 */
export function CrmSortHeader(props: {
  sortId: SystemSortOption;
  label: string;
  align: 'start' | 'end';
  title?: string;
}) {
  const { soup, host } = useCrmWorkspace();
  const active = () => soup.sort.active()[0]?.id === props.sortId;
  const reversed = () => active() && soup.sort.active()[0]?.reversed === true;
  const sort = (event: MouseEvent) => {
    if (active()) soup.sort.flip(props.sortId);
    else soup.sort.setAll([props.sortId]);
    // After a mouse click, Enter belongs to the list's highlighted row again;
    // a header reached by keyboard keeps focus and sorts on Enter.
    if (event.detail > 0) host.focus();
  };

  return (
    <button
      type="button"
      onClick={sort}
      title={props.title}
      // Enter sorts, like Space; the list's Enter would open the focused row.
      data-owns-enter
      class={cn(
        'group/sort flex items-center gap-1 min-w-0 h-full',
        props.align === 'end' && 'w-full justify-end',
        'hover:text-ink transition-colors',
        active() && 'text-ink'
      )}
    >
      <span class="truncate">{props.label}</span>
      <ArrowDownIcon
        class={cn(
          'size-3 shrink-0 transition-[rotate,opacity]',
          active()
            ? 'text-ink'
            : 'text-ink-extra-muted opacity-0 group-hover/sort:opacity-100 group-focus-visible/sort:opacity-100',
          reversed() && 'rotate-180'
        )}
      />
    </button>
  );
}
