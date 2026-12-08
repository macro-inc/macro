import { ViewSidebar } from '@app/components/view-shell';
import { createMobileListSearch } from '@app/components/view-shell/create-mobile-list-search';
import { MobileListLayout } from '@app/components/view-shell/MobileListLayout';
import { t } from '@app/lib/i18n';
import { activeElement } from '@app/signal/focus';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { MobileCreateButton } from '@components/app/mobile/MobileCreateButton';
import {
  MobileListSearchField,
  useMobileListSearchEscape,
} from '@components/app/mobile/MobileListSearchField';
import { PillTabs } from '@components/app/mobile/PillTabs';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { useSplitBackInterceptor } from '@components/app/split-layout/back-interceptor';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { triggerFocusInput } from '@core/directive/focusInput';
import { useAndroidBackNavigation } from '@core/mobile/androidBack';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { isEditableInput } from '@core/util/isEditableInput';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, CommandMenuSearchInput } from '@ui';
import { Show, type Signal, untrack } from 'solid-js';
import { isComposing } from '../../components/composing';
import type { RoutinesListMobileLayoutProps } from '../../components/routines-list';
import type { RoutineListTab } from '../../routine-navigation';

function RoutineSearchField(props: {
  search: Signal<string>;
  restored: boolean;
  ref(input: HTMLInputElement): void;
  onCancel(): void;
  onLeave(): void;
}) {
  const [search, setSearch] = props.search;
  let input: HTMLInputElement | undefined;
  let selectOnFocus = untrack(() => props.restored);
  useMobileListSearchEscape({ input: () => input, onLeave: props.onLeave });
  // Back in a split pane leaves the search before it leaves Routines.
  const panel = useSplitPanel();
  useSplitBackInterceptor(() => {
    if (panel?.isPanelActive() === false) return false;
    props.onLeave();
    return true;
  });
  const keepFocus = (event: Event) => event.preventDefault();

  return (
    <MobileListSearchField
      onCancel={props.onCancel}
      trailing={
        <Show when={search()}>
          <Button
            aria-label={t('searchResults.clearSearch')}
            variant="ghost"
            size="icon-sm"
            onPointerDown={keepFocus}
            onMouseDown={keepFocus}
            onClick={() => setSearch('')}
          >
            <XIcon class="size-4" />
          </Button>
        </Show>
      }
    >
      <CommandMenuSearchInput
        ref={(element: HTMLInputElement) => {
          input = element;
          props.ref(element);
        }}
        type="search"
        enterkeyhint="search"
        autocomplete="off"
        aria-label={t('routinesList.search')}
        placeholder={t('routinesList.search')}
        class="min-w-0 flex-1 text-base [&::-webkit-search-cancel-button]:hidden"
        value={search()}
        onInput={(event) => setSearch(event.currentTarget.value)}
        onFocus={(event) => {
          if (!selectOnFocus) return;
          selectOnFocus = false;
          event.currentTarget.select();
        }}
        onKeyDown={(event) => {
          if (event.key === 'Enter' && !isComposing(event)) input?.blur();
        }}
      />
    </MobileListSearchField>
  );
}

/** Return to the previous page or reopen the workspace drawer. */
export function MobileRoutinesListLeading(props: {
  fromDrawer: boolean;
  onBack(): void;
}) {
  return (
    <Show
      when={props.fromDrawer}
      fallback={<MobileHeader.Back onBack={props.onBack} />}
    >
      <ViewSidebar.Toggle action="expand" presentation="pill" />
    </Show>
  );
}

/** The Routines list opens its composer from the floating New action. */
export function MobileRoutinesCreateAction(props: { onCreate(): void }) {
  return (
    <FloatRegion
      region="accessory"
      active={() =>
        !virtualKeyboardVisible() && !isEditableInput(activeElement())
      }
    >
      <div class="flex justify-end px-(--mobile-chrome-gutter)">
        <MobileCreateButton
          label={t('create.routineLabel')}
          ariaLabel={t('routinesList.newRoutine')}
          onClick={props.onCreate}
        />
      </div>
    </FloatRegion>
  );
}

/** The collection header follows Inbox: pills give way to search in place. */
export function MobileRoutinesListLayout(props: RoutinesListMobileLayoutProps) {
  const panel = useSplitPanel();
  const [search, setSearch] = props.search;
  const searchPage = createMobileListSearch({
    available: () => true,
    search,
    setSearch,
  });
  let input: HTMLInputElement | undefined;
  const openSearch = () => {
    searchPage.open();
    triggerFocusInput(() => input);
  };
  props.registerSearchFocus?.(openSearch);
  useAndroidBackNavigation(() => {
    if (!searchPage.searching() || panel?.isPanelActive() === false)
      return false;
    searchPage.leave();
    return true;
  });

  return (
    <MobileListLayout
      header={
        <Show
          when={searchPage.searching()}
          fallback={
            <div class="flex min-w-0 items-center gap-2">
              <PillTabs<RoutineListTab>
                scrollable
                class="-ml-(--mobile-chrome-gutter) min-w-0 flex-1"
                contentClass="px-(--mobile-chrome-gutter)"
                leading={props.leading}
                items={
                  props.discover
                    ? [
                        { value: 'all', label: t('routinesList.all') },
                        {
                          value: 'discover',
                          label: t('routineSuggestions.discover'),
                        },
                      ]
                    : []
                }
                value={props.tab}
                onChange={props.onTabChange}
              />
              <Button
                aria-label={t('routinesList.search')}
                variant="ghost"
                size="icon-md"
                finish="island"
                class="shrink-0"
                onPointerDown={(event) => event.preventDefault()}
                onMouseDown={(event) => event.preventDefault()}
                onClick={openSearch}
              >
                <SearchIcon class="size-6 shrink-0" />
              </Button>
              <Button
                aria-label={t('routinesList.create')}
                variant="ghost"
                size="icon-md"
                finish="island"
                class="shrink-0"
                onClick={props.onCreate}
              >
                <PlusIcon class="size-6 shrink-0" />
              </Button>
            </div>
          }
        >
          <RoutineSearchField
            ref={(element) => (input = element)}
            search={props.search}
            restored={searchPage.restored()}
            onCancel={searchPage.close}
            onLeave={searchPage.leave}
          />
        </Show>
      }
    >
      {props.children}
    </MobileListLayout>
  );
}
