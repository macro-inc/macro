import { SearchBar, useViewControlHotkeys } from '@app/components/view-shell';
import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { MobileListLayout } from '@app/components/view-shell/MobileListLayout';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { type JSX, type ParentProps, Show } from 'solid-js';
import {
  CRM_SUBVIEW_FLOAT_PRIORITY,
  CrmMobileCreatePill,
} from '../components/crm-mobile-create-pill';
import { useCrmWorkspace } from '../context/workspace-context';

/** Workspace lists share the app header; record tabs keep their own toolbar. */
export function ActivitySection(
  props: ParentProps<{
    label: string;
    searchLabel: string;
    title?: JSX.Element;
    search: string;
    onSearchChange: (value: string) => void;
    createLabel: string;
    mobileCreateLabel?: string;
    mobileCreateAriaLabel?: string;
    onCreate: () => void;
    controls?: JSX.Element;
  }>
) {
  const view = useCrmWorkspace();
  let focusSearch: (() => void) | undefined;
  useViewControlHotkeys({
    scopeId: view.host.scopeId,
    enabled: view.host.isActive,
    search: {
      description: props.searchLabel,
      run: () => {
        focusSearch?.();
        return true;
      },
    },
  });

  return (
    <section
      aria-label={props.label}
      class="@container/record flex min-h-0 min-w-0 flex-1 flex-col"
    >
      <MobileListLayout
        header={
          isTouchDevice() ? (
            <div class="flex min-w-0 items-center gap-3">
              {props.controls}
              <SearchBar
                ref={(element) => {
                  focusSearch = () => {
                    element.focus();
                    element.select();
                  };
                }}
                size="sm"
                label={props.searchLabel}
                value={props.search}
                onValueChange={props.onSearchChange}
                onEscape={view.host.focus}
                class="min-w-0 flex-1"
              />
            </div>
          ) : undefined
        }
      >
        <Show when={!isTouchDevice()}>
          <ListHeader title={props.title ?? props.label}>
            {props.controls}
            <ViewCreateButton
              aria-label={props.createLabel}
              tooltip={props.createLabel}
              onClick={props.onCreate}
            />
            <ListHeaderSearch
              label={props.searchLabel}
              value={props.search}
              onValueChange={props.onSearchChange}
              focusResults={view.host.focus}
              registerFocus={(focus) => (focusSearch = focus)}
            />
          </ListHeader>
        </Show>
        <div class="flex min-h-0 flex-1 flex-col overflow-y-auto px-2 pb-6 touch:pb-[calc(var(--mobile-content-inset-bottom,0px)+1.5rem)] touch:pt-(--mobile-content-inset-top)">
          {props.children}
        </div>
        <CrmMobileCreatePill
          priority={CRM_SUBVIEW_FLOAT_PRIORITY}
          action={{
            label: props.mobileCreateLabel ?? props.createLabel,
            ariaLabel: props.mobileCreateAriaLabel ?? props.createLabel,
            onClick: () => props.onCreate(),
          }}
        />
      </MobileListLayout>
    </section>
  );
}
