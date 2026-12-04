import { MobileFilterDrawer } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { Key } from '@solid-primitives/keyed';
import { batch, createMemo } from 'solid-js';
import {
  type ConversationFiltersProps,
  conversationFilterGroups,
} from '../../../components/conversation-filters/conversation-filters';
import { activeFilterCount } from '../../../core/conversation-filters';

/** The phone shell uses the same filter values in the standard filter sheet. */
export function ConversationFiltersDrawer(props: ConversationFiltersProps) {
  const groups = createMemo(() => conversationFilterGroups(props.agents));
  return (
    <MobileFilterDrawer
      triggerLabel={t('agentWork.filterConversations')}
      label={t('agentWork.filterConversations')}
      activeCount={
        activeFilterCount(props.filters) + (props.showUnlistedRuns ? 1 : 0)
      }
      onClear={() =>
        batch(() => {
          props.onClearFilters();
          props.onShowUnlistedRunsChange(false);
        })
      }
    >
      <div class="flex flex-col gap-4 px-3">
        {/* Keyed so loading more conversations keeps the open sheet's rows. */}
        <Key each={groups()} by="id">
          {(group) => (
            <div>
              <MobileDrawer.Label>{group().label}</MobileDrawer.Label>
              <MobileDrawer.Section>
                <Key each={group().options} by="id">
                  {(option) => (
                    <MobileFilterDrawer.Option
                      icon={option().icon?.()}
                      checked={props.filters[group().id].some(
                        (value) => value === option().id
                      )}
                      onChange={(selected) =>
                        props.onFilterChange(group().id, option().id, selected)
                      }
                    >
                      {option().label}
                    </MobileFilterDrawer.Option>
                  )}
                </Key>
              </MobileDrawer.Section>
            </div>
          )}
        </Key>
        <MobileDrawer.Section>
          <MobileFilterDrawer.Option
            checked={props.showUnlistedRuns}
            onChange={props.onShowUnlistedRunsChange}
          >
            {t('viewMenus.showHiddenRoutineRuns')}
          </MobileFilterDrawer.Option>
        </MobileDrawer.Section>
      </div>
    </MobileFilterDrawer>
  );
}
