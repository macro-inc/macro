import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import FileIcon from '@icon/system/regular/file.svg';
import LayoutIcon from '@icon/system/regular/layout.svg';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { DropdownSearchInput } from '@property/editors/selectors/PropertyOptionSelector';
import { useSearchInputFocus } from '@property/utils/focus';
import {
  Button,
  type ButtonVariant,
  buttonClasses,
  cn,
  Dialog,
  Dropdown,
  type ManagedDialogProps,
} from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createContext,
  createSignal,
  For,
  type JSX,
  Match,
  Show,
  Suspense,
  Switch,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { TemplatePickerItem } from '../core/template-picker';

export type TemplatePickerLabels = {
  pickerTitle: string;
  selected: (name: string) => string;
  search: string;
  none: string;
  loadError: string;
  retry: string;
  empty: string;
  noMatches: string;
  personal: string;
  editNamed: (name: string) => string;
  new: string;
  reset: string;
  update: string;
};

type TemplateChoicesProps = {
  labels?: Partial<TemplatePickerLabels>;
  items: readonly TemplatePickerItem[];
  loading: boolean;
  error: boolean;
  loadMore?: () => void;
  hasMore?: boolean;
  loadingMore?: boolean;
  selectedKey: string;
  selectedLabel: string;
  teamName: string;
  dirty: boolean;
  pending: boolean;
  onReset?: () => void;
  onUpdate?: () => void;
  onSelectNone(): void;
  onNew?: () => void;
  onRetry(): void;
};

const TemplateSurfaceContext = createContext<{ menu: boolean }>();

function useTemplateSurface() {
  const surface = useContext(TemplateSurfaceContext);
  if (!surface) throw new Error('Template choices require a surface');
  return surface;
}

function TemplateOption(props: {
  value: string;
  selected: boolean;
  label?: string;
  disabled?: boolean;
  children: JSX.Element;
  onSelect(): void;
}) {
  const surface = useTemplateSurface();
  return (
    <Show
      when={surface.menu}
      fallback={
        <Button
          variant="ghost"
          size="sm"
          fullWidth
          class="min-w-0 justify-start"
          aria-label={props.label}
          aria-pressed={props.selected}
          disabled={props.disabled}
          onClick={props.onSelect}
        >
          {props.children}
        </Button>
      }
    >
      <Dropdown.RadioItem
        value={props.value}
        class="min-w-0 flex-1 group-hover/template:bg-ink/5 group-focus-within/template:bg-ink/5"
        aria-label={props.label}
        textValue={props.label}
        disabled={props.disabled}
        onSelect={props.onSelect}
      >
        {props.children}
      </Dropdown.RadioItem>
    </Show>
  );
}

function TemplateCommand(props: {
  variant?: ButtonVariant;
  disabled?: boolean;
  closeOnSelect?: boolean;
  children: JSX.Element;
  onSelect(): void;
}) {
  const surface = useTemplateSurface();
  const menuClass = () => {
    if (!props.variant) return 'min-w-0 flex-1';
    return buttonClasses({
      variant: props.variant,
      size: 'sm',
      class: 'w-auto data-highlighted:overlay-hover',
    });
  };
  return (
    <Show
      when={surface.menu}
      fallback={
        <Button
          variant={props.variant ?? 'ghost'}
          size="sm"
          fullWidth={!props.variant}
          class={cn(!props.variant && 'min-w-0 justify-start')}
          disabled={props.disabled}
          onClick={props.onSelect}
        >
          {props.children}
        </Button>
      }
    >
      <Dropdown.Item
        class={menuClass()}
        disabled={props.disabled}
        closeOnSelect={props.closeOnSelect}
        onSelect={props.onSelect}
      >
        {props.children}
      </Dropdown.Item>
    </Show>
  );
}

function TemplateEdit(props: {
  label: string;
  disabled: boolean;
  onSelect(): void;
}) {
  const surface = useTemplateSurface();
  return (
    <Show
      when={surface.menu}
      fallback={
        <Button
          variant="ghost"
          size="icon-xs"
          class="shrink-0"
          aria-label={props.label}
          disabled={props.disabled}
          onClick={props.onSelect}
        >
          <PencilIcon class="size-4" />
        </Button>
      }
    >
      <Dropdown.Item
        class={buttonClasses({
          variant: 'ghost',
          size: 'icon-xs',
          class: 'data-highlighted:overlay-hover',
        })}
        aria-label={props.label}
        textValue={props.label}
        disabled={props.disabled}
        closeOnSelect={false}
        onSelect={props.onSelect}
      >
        <PencilIcon class="size-4" />
      </Dropdown.Item>
    </Show>
  );
}

function TemplateLoading() {
  return (
    <Skeleton.List label={t('common.loading')} variant="entity" count={4} />
  );
}

function TemplateChoices(
  props: TemplateChoicesProps & { menu: boolean; onClose(): void }
) {
  const [search, setSearch] = createSignal('');
  const [searchInput, setSearchInput] = createSignal<HTMLInputElement>();
  let choices: HTMLDivElement | undefined;
  // The menu takes focus as it mounts; the touch sheet leaves search to a tap.
  useSearchInputFocus(searchInput, () => props.menu);
  const filtered = () => {
    const query = search().trim().toLocaleLowerCase();
    return props.items.filter((item) =>
      item.label.toLocaleLowerCase().includes(query)
    );
  };
  const run = (action: () => void) => {
    props.onClose();
    action();
  };
  const openEditor = (action: () => void) => {
    props.onClose();
    // Mount the dialog after the closing menu's pointer/focus event has finished.
    queueMicrotask(action);
  };
  const nearEnd: JSX.EventHandler<HTMLDivElement, Event> = (event) => {
    if (
      !props.loadMore ||
      !props.hasMore ||
      props.loading ||
      props.loadingMore ||
      props.error
    )
      return;
    const list = event.currentTarget;
    if (list.scrollHeight - list.scrollTop - list.clientHeight <= 80)
      props.loadMore();
  };
  return (
    <TemplateSurfaceContext.Provider
      value={{
        get menu() {
          return props.menu;
        },
      }}
    >
      <div class="flex min-h-0 flex-col">
        <div class="shrink-0">
          <DropdownSearchInput
            inputRef={setSearchInput}
            value={search()}
            onInput={setSearch}
            placeholder={props.labels?.search ?? t('create.taskTemplateSearch')}
            onKeyDown={(event) => {
              if (event.key === 'Escape' || event.key === 'Tab') return;
              event.stopPropagation();
              if (event.key === 'ArrowDown') {
                event.preventDefault();
                choices
                  ?.querySelector<HTMLElement>(
                    '[role="menuitem"], [role="menuitemradio"], button'
                  )
                  ?.focus();
              }
            }}
          />
        </div>
        <div
          ref={choices}
          onScroll={nearEnd}
          class="flex max-h-80 min-h-0 flex-col overflow-y-auto overscroll-contain p-1.5"
          onKeyDown={(event) => {
            if (props.menu && event.key === 'ArrowUp') {
              const first = choices?.querySelector(
                '[role="menuitem"], [role="menuitemradio"]'
              );
              if (first === event.target) {
                event.preventDefault();
                event.stopPropagation();
                searchInput()?.focus();
              }
            }
          }}
        >
          <TemplateOption
            value="none"
            selected={props.selectedKey === 'none'}
            disabled={props.pending}
            onSelect={() => run(props.onSelectNone)}
          >
            <FileIcon class="size-4 shrink-0" />
            <span class="min-w-0 flex-1">
              {props.labels?.none ?? t('create.taskTemplateNone')}
            </span>
            <Show when={props.selectedKey === 'none'}>
              <CheckIcon class="size-3.5 shrink-0 text-accent" />
            </Show>
          </TemplateOption>
          <Switch>
            <Match when={props.error}>
              <div class="flex flex-col items-start gap-2 px-2 py-3 text-sm">
                <p role="alert" class="text-failure-ink">
                  {props.labels?.loadError ?? t('create.taskTemplateLoadError')}
                </p>
                <TemplateCommand closeOnSelect={false} onSelect={props.onRetry}>
                  {props.labels?.retry ?? t('create.taskTemplateRetry')}
                </TemplateCommand>
              </div>
            </Match>
            <Match when={props.loading && props.items.length === 0}>
              <TemplateLoading />
            </Match>
            <Match when={filtered().length === 0}>
              <div
                role="status"
                class="flex flex-col items-center gap-2 px-5 py-6 text-center"
              >
                <LayoutIcon class="size-6 text-ink-muted" />
                <p class="text-sm font-medium">
                  {props.items.length === 0
                    ? (props.labels?.empty ?? t('create.taskTemplateEmpty'))
                    : (props.labels?.noMatches ??
                      t('create.taskTemplateNoMatches'))}
                </p>
              </div>
            </Match>
          </Switch>
          <For each={[false, true]}>
            {(shared) => (
              <Show when={filtered().some((item) => item.shared === shared)}>
                <Dynamic
                  component={props.menu ? Dropdown.Group : 'div'}
                  class="p-0"
                >
                  <Dynamic
                    component={props.menu ? Dropdown.GroupLabel : 'p'}
                    class={
                      props.menu
                        ? undefined
                        : 'px-2 h-7 flex items-center text-xs text-ink-extra-muted'
                    }
                  >
                    {shared
                      ? props.teamName
                      : (props.labels?.personal ??
                        t('create.taskTemplatePersonal'))}
                  </Dynamic>
                  <For
                    each={filtered().filter((item) => item.shared === shared)}
                  >
                    {(item) => (
                      <div class="group/template relative min-w-0">
                        <TemplateOption
                          value={item.key}
                          selected={props.selectedKey === item.key}
                          label={item.label}
                          disabled={props.pending || props.loading}
                          onSelect={() => run(item.select)}
                        >
                          <div
                            class={cn(
                              'flex min-w-0 flex-1 items-center gap-1.5',
                              item.edit && 'pr-7'
                            )}
                          >
                            <LayoutIcon class="size-4 shrink-0" />
                            <span class="min-w-0 flex-1 truncate">
                              {item.label}
                            </span>
                            <Show
                              when={
                                props.dirty && props.selectedKey === item.key
                              }
                            >
                              <span class="size-1.5 shrink-0 rounded-full bg-accent" />
                            </Show>
                            <Show when={props.selectedKey === item.key}>
                              <CheckIcon class="size-3.5 shrink-0 text-accent" />
                            </Show>
                          </div>
                        </TemplateOption>
                        <Show when={item.edit}>
                          {(edit) => (
                            <div class="absolute right-1 top-1/2 -translate-y-1/2 opacity-0 group-hover/template:opacity-100 group-focus-within/template:opacity-100 touch:opacity-100">
                              <TemplateEdit
                                label={
                                  props.labels?.editNamed?.(item.label) ??
                                  t('create.taskTemplateEditNamed', {
                                    name: item.label,
                                  })
                                }
                                disabled={props.pending || props.loading}
                                onSelect={() => openEditor(edit())}
                              />
                            </div>
                          )}
                        </Show>
                      </div>
                    )}
                  </For>
                </Dynamic>
              </Show>
            )}
          </For>
          <Show when={props.hasMore && props.loadMore && !props.error}>
            <TemplateCommand
              closeOnSelect={false}
              disabled={props.loading || props.loadingMore}
              onSelect={() => props.loadMore?.()}
            >
              {t('common.showMore')}
            </TemplateCommand>
          </Show>
          <Show when={props.onNew}>
            {(create) => (
              <>
                <Dropdown.Separator class="my-1 border-edge-muted" />
                <TemplateCommand
                  closeOnSelect={false}
                  disabled={props.pending || props.loading}
                  onSelect={() => openEditor(create())}
                >
                  <PlusIcon class="size-4 shrink-0" />
                  <span class="min-w-0 flex-1">
                    {props.labels?.new ?? t('create.taskTemplateNew')}
                  </span>
                </TemplateCommand>
              </>
            )}
          </Show>
          <Show when={props.dirty && props.onReset && props.onUpdate}>
            <Dropdown.Separator class="my-1 border-edge-muted" />
            <div class="flex items-center justify-between gap-2 p-1.5">
              <TemplateCommand
                variant="ghost"
                disabled={props.pending || props.loading}
                onSelect={() => props.onReset && run(props.onReset)}
              >
                {props.labels?.reset ?? t('create.taskTemplateReset')}
              </TemplateCommand>
              <TemplateCommand
                variant="primary"
                disabled={props.pending || props.loading}
                onSelect={() => props.onUpdate && run(props.onUpdate)}
              >
                {props.labels?.update ?? t('create.taskTemplateUpdate')}
              </TemplateCommand>
            </div>
          </Show>
          <Show when={props.loadingMore}>
            <Skeleton.List
              label={t('common.loading')}
              variant="entity"
              count={2}
            />
          </Show>
        </div>
      </div>
    </TemplateSurfaceContext.Provider>
  );
}

/** Anchored desktop picker; the trigger keeps the shared Button styling. */
export function TemplateDropdown(
  props: ManagedDialogProps & TemplateChoicesProps & { disabled: boolean }
) {
  return (
    <Dropdown
      open={props.open}
      onOpenChange={props.onOpenChange}
      placement="bottom-start"
    >
      <Dropdown.Trigger
        variant="secondary"
        size="sm"
        disabled={props.disabled}
        class="max-w-full min-w-0"
        tooltip={
          props.labels?.selected?.(props.selectedLabel) ??
          t('create.taskTemplateSelected', {
            name: props.selectedLabel,
          })
        }
      >
        <Show
          when={props.selectedKey === 'none'}
          fallback={<LayoutIcon class="size-4 shrink-0" />}
        >
          <FileIcon class="size-4 shrink-0" />
        </Show>
        <span class="min-w-0 max-w-50 truncate">{props.selectedLabel}</span>
        <Show when={props.dirty}>
          <span class="size-1.5 shrink-0 rounded-full bg-accent" />
        </Show>
        <CaretDownIcon class="size-3 shrink-0" />
      </Dropdown.Trigger>
      <Dropdown.Content
        class="min-w-[min(22rem,calc(100vw-2rem))] max-w-[calc(100vw-2rem)] max-h-none p-0"
        aria-label={
          props.labels?.pickerTitle ?? t('create.taskTemplatePickerTitle')
        }
        onOpenAutoFocus={(event) => event.preventDefault()}
      >
        <Suspense fallback={<TemplateLoading />}>
          <Dropdown.RadioGroup value={props.selectedKey}>
            <TemplateChoices
              {...props}
              menu
              onClose={() => props.onOpenChange(false)}
            />
          </Dropdown.RadioGroup>
        </Suspense>
      </Dropdown.Content>
    </Dropdown>
  );
}

/** The shared Dialog supplies the touch picker sheet. */
export function TemplatePicker(
  props: ManagedDialogProps & TemplateChoicesProps
) {
  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      position="center"
      class="w-120 max-w-[calc(100vw-2rem)]"
      // Hold focus on the sheet; the keyboard rises only when search is tapped.
      onOpenAutoFocus={(event) => {
        event.preventDefault();
        if (event.target instanceof HTMLElement) event.target.focus();
      }}
    >
      <div class="flex min-h-0 flex-col gap-3 p-3">
        <div class="flex flex-col gap-1 px-2 pt-2">
          <Dialog.Title class="text-base font-medium">
            {props.labels?.pickerTitle ?? t('create.taskTemplatePickerTitle')}
          </Dialog.Title>
        </div>
        <Suspense fallback={<TemplateLoading />}>
          <TemplateChoices
            {...props}
            menu={false}
            onClose={() => props.onOpenChange(false)}
          />
        </Suspense>
      </div>
    </Dialog>
  );
}
