import {
  Entity,
  type EntityData,
  isCrmCompanyEntity,
  MultiSelectCheckbox,
  UnreadIndicator,
} from '@entity';
import type { LayoutProps } from '@entity/composed/list-entity/shared';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import { companyGridTemplate } from '../components/company-grid-template';
import { ArchivedRecordBadge } from '../components/record-archived-status';

/**
 * Grid row layout for the Customers list: company name and primary domain,
 * and a trailing Last Interaction timestamp.
 */
export function CompanyGridLayout(props: LayoutProps) {
  const primaryDomain = () => {
    const entity = props.entity as EntityData;
    return isCrmCompanyEntity(entity) ? entity.domains[0]?.domain : undefined;
  };

  return (
    <Entity.Layout
      class="w-full min-h-[inherit] items-center text-sm px-2 gap-2 grid grid-rows-[1fr]"
      style={companyGridTemplate(!!props.hideCheckbox)}
    >
      <Show when={!props.hideCheckbox}>
        <Entity.Slot placement="indicator" class="relative size-full group">
          <div class="absolute inset-0 grid place-items-center group-hover:opacity-0">
            <UnreadIndicator active={props.unread} />
          </div>
          <div
            class={cn(
              'absolute inset-0 grid place-items-center opacity-0 group-hover:opacity-100',
              {
                'opacity-100': props.checked,
              }
            )}
          >
            <MultiSelectCheckbox
              checked={props.checked}
              onChecked={props.onChecked}
            />
          </div>
        </Entity.Slot>
      </Show>

      <Entity.Slot
        placement="content"
        class="ph-no-capture font-medium truncate items-center gap-2 flex min-w-0"
      >
        <div class="size-4 shrink-0">
          <Entity.Icon entity={props.entity} streamState={props.streamState} />
        </div>
        <span class="truncate min-w-0">
          <Entity.Title entity={props.entity} />
        </span>
        <Show when={isCrmCompanyEntity(props.entity) && props.entity.hidden}>
          <ArchivedRecordBadge />
        </Show>
        {/* The domain takes only the room the name leaves, so a name is cut
            only once its domain is gone. */}
        <Show when={primaryDomain()}>
          {(domain) => (
            <span class="min-w-0 flex-1 basis-0 truncate text-xs font-normal text-ink-extra-muted">
              {domain()}
            </span>
          )}
        </Show>
      </Entity.Slot>

      {/* Last interaction — `updatedAt` carries crm_companies.last_interaction,
          kept fresh from synced workspace emails. */}
      <Entity.Slot
        placement="timestamp"
        class="text-xs text-right text-ink-extra-muted font-light"
      >
        <Entity.Timestamp entity={props.entity} />
      </Entity.Slot>
    </Entity.Layout>
  );
}
