import { MobileFilterDrawer, ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { useAddInboxFlow } from '@core/email-link';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import AtIcon from '@icon/system/regular/at.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrayIcon from '@icon/system/regular/tray.svg';
import { useMailAccountsQuery } from '@queries/email/mail-accounts';
import {
  AvatarGroup,
  Button,
  ButtonGroup,
  cn,
  Dropdown,
  pressHandlers,
  Tooltip,
} from '@ui';
import { createMemo, For, type JSX, Show } from 'solid-js';
import { fromInboxOptions } from '../../email-compose/core/email-sender';
import { useEmailView } from '../email-view-context';
import { InboxAvatar } from './InboxAvatar';

const ALL_INBOXES_ID = 'all';

type InboxOption = {
  id: string;
  label: string;
  photoUrl?: string;
  inboxId?: string;
  aliasAddress?: string;
  /** The address of the inbox a send-as alias belongs to. */
  aliasOf?: string;
};

/**
 * The user's linked inboxes: all of them, or any chosen set. `undefined` in
 * view state means all. The account pickers choose one inbox at a time; the
 * Filters menu and the mobile drawer can choose several, which the pickers
 * then name by count. Send-as aliases (which Gmail can add on its own, e.g. for a Gmailify
 * account) filter their inbox by address; they are never counted as inboxes.
 */
function useInboxSelection() {
  const { state, setInboxIds, setAliasFilter } = useEmailView();
  const linksQuery = useMailAccountsQuery();
  const addInbox = useAddInboxFlow();

  const options = createMemo((): InboxOption[] => {
    const links = linksQuery.isSuccess ? (linksQuery.data?.links ?? []) : [];
    return fromInboxOptions(links).map((option) => ({
      id: option.id,
      inboxId: option.inboxId,
      label: option.email_address,
      photoUrl: option.photo_url ?? undefined,
      aliasAddress: option.isAlias ? option.email_address : undefined,
      aliasOf: option.isAlias
        ? links.find((link) => link.id === option.inboxId)?.email_address
        : undefined,
    }));
  });
  const inboxes = () => options().filter((option) => !option.aliasAddress);
  // Disconnected inboxes whose data is still being deleted: listed with their
  // state, never selectable.
  const removing = createMemo((): InboxOption[] =>
    linksQuery.isSuccess
      ? (linksQuery.data?.removing ?? []).map((link) => ({
          id: link.id,
          label: link.email_address,
          photoUrl: link.photo_url ?? undefined,
        }))
      : []
  );
  const soleInbox = () => (inboxes().length === 1 ? inboxes()[0] : undefined);

  const isAll = () => state.inboxIds === undefined && !state.aliasFilter;
  // A persisted alias still needs a clear/switch control if it disappears.
  const hasMultipleInboxes = () => inboxes().length > 1 || !!state.aliasFilter;
  const isSelected = (id: string) =>
    state.aliasFilter
      ? selectedId() === id
      : soleInbox()?.id === id || !!state.inboxIds?.includes(id);
  const selectedId = () => {
    if (state.aliasFilter)
      return `${state.aliasFilter.inboxId}:${state.aliasFilter.emailAddress.toLowerCase()}`;
    const ids = state.inboxIds;
    return ids?.length === 1 ? ids[0] : undefined;
  };
  const selectedOption = (): InboxOption | undefined => {
    const id = selectedId();
    if (id === undefined) return undefined;
    const option = options().find((option) => option.id === id);
    const alias = state.aliasFilter;
    if (option || !alias) return option;
    return {
      id,
      label: alias.emailAddress,
      aliasAddress: alias.emailAddress,
      aliasOf: inboxes().find((inbox) => inbox.id === alias.inboxId)?.label,
    };
  };

  /** The selected inbox, or the only one while all are shown. */
  const shownOption = () =>
    selectedOption() ?? (isAll() ? soleInbox() : undefined);
  const label = () => {
    const sole = selectedOption();
    if (sole) return sole.label;
    if (isAll()) return t('viewMenus.allInboxes');
    const count = state.inboxIds?.length ?? 0;
    if (count === 0) return t('viewMenus.noInboxes');
    return t('viewMenus.inboxCount', { count });
  };

  return {
    options,
    removing,
    shownOption,
    hasMultipleInboxes,
    addInbox: () => fireAndForget(addInbox(), 'add-inbox'),
    isAll,
    isSelected,
    selectedOption,
    selectAll: () => setInboxIds(undefined),
    /** Adds or removes one inbox; an alias still replaces the selection. */
    toggle: (id: string) => {
      const option = options().find((option) => option.id === id);
      if (!option) return;
      if (option.aliasAddress && option.inboxId) {
        setAliasFilter({
          inboxId: option.inboxId,
          emailAddress: option.aliasAddress,
        });
        return;
      }
      const current = state.aliasFilter ? [] : (state.inboxIds ?? []);
      setInboxIds(
        current.includes(id)
          ? current.filter((inbox) => inbox !== id)
          : [...current, id]
      );
    },
    select: (id: string) => {
      const option = options().find((option) => option.id === id);
      if (!option) return;
      if (option.aliasAddress && option.inboxId)
        setAliasFilter({
          inboxId: option.inboxId,
          emailAddress: option.aliasAddress,
        });
      else setInboxIds([option.id]);
    },
    /** What the pickers name: the shown inbox, the selection, or that none is connected. */
    shownLabel: () =>
      shownOption()?.label ??
      (options().length ? label() : t('emailAccounts.noInboxesConnected')),
  };
}

/** An alias is another address of an inbox, so it never gets an account avatar. */
function InboxOptionAvatar(props: { option: InboxOption; class?: string }) {
  return (
    <Show
      when={!props.option.aliasAddress}
      fallback={
        <AtIcon
          aria-hidden="true"
          class={cn('size-4 shrink-0 text-ink-muted', props.class)}
        />
      }
    >
      <InboxAvatar
        address={props.option.label}
        photoUrl={props.option.photoUrl}
        class={props.class}
      />
    </Show>
  );
}

function InboxOptionLabel(props: { option: InboxOption }) {
  const title = () =>
    props.option.aliasOf
      ? t('emailAccounts.addressAliasOf', {
          address: props.option.label,
          inbox: props.option.aliasOf,
        })
      : props.option.label;
  return (
    <span class="flex min-w-0 flex-1 items-baseline gap-1.5" title={title()}>
      <span class="truncate">{props.option.label}</span>
      <Show when={props.option.aliasAddress}>
        <Show
          when={props.option.aliasOf}
          fallback={
            <span class="shrink-0 text-xs text-ink-muted">
              {t('emailAccounts.alias')}
            </span>
          }
        >
          {(inbox) => (
            <span class="shrink-0 text-xs text-ink-muted">
              <span aria-hidden="true">{t('emailAccounts.alias')}</span>
              <span class="sr-only">
                {t('emailAccounts.aliasOf', { inbox: inbox() })}
              </span>
            </span>
          )}
        </Show>
      </Show>
    </span>
  );
}

function RemovingInboxMenuItems(props: {
  selection: ReturnType<typeof useInboxSelection>;
}) {
  return (
    <For each={props.selection.removing()}>
      {(option) => {
        let label!: HTMLSpanElement;
        return (
          <Tooltip
            label={option.label}
            class="w-full"
            tabIndex={0}
            measureTarget={() => label}
          >
            <Dropdown.Item disabled>
              <span
                aria-hidden="true"
                class="flex size-4 shrink-0 items-center justify-center [&_svg]:size-4"
              >
                <InboxOptionAvatar option={option} />
              </span>
              <span ref={label} class="min-w-0 flex-1 truncate">
                {option.label}
              </span>
              <span class="shrink-0 text-xs text-ink-muted">
                {t('emailAccounts.removing')}
              </span>
            </Dropdown.Item>
          </Tooltip>
        );
      }}
    </For>
  );
}

function AllInboxesAvatar(props: { options: readonly InboxOption[] }) {
  const inboxes = () =>
    props.options.filter((option) => !option.aliasAddress).slice(0, 2);

  return (
    <Show
      when={!isTouchDevice() && inboxes().length > 0}
      fallback={<TrayIcon aria-hidden="true" class="size-4 shrink-0" />}
    >
      <AvatarGroup size="sm" aria-hidden="true">
        <For each={inboxes()}>
          {(option) => <InboxOptionAvatar option={option} />}
        </For>
      </AvatarGroup>
    </Show>
  );
}

function InboxAccountGroup(props: {
  selection: ReturnType<typeof useInboxSelection>;
  class?: string;
}) {
  const selection = props.selection;
  const selectedOption = selection.shownOption;
  const label = selection.shownLabel;

  return (
    <ViewSidebar.Section
      id="accounts"
      label={t('emailAccounts.accounts')}
      aria-label={t('emailAccounts.emailAccounts')}
      pinned
      class={cn(
        'shrink-0 rounded-xl border border-edge-button bg-control not-touch:elevated p-1',
        props.class
      )}
    >
      <ViewSidebar.SectionHeader>
        <h2 class="px-2 pt-1 pb-1.5 text-xs font-medium text-ink-muted">
          {t('emailAccounts.accounts')}
        </h2>
      </ViewSidebar.SectionHeader>
      <Dropdown placement="bottom-start">
        <Dropdown.Trigger
          variant="ghost"
          size="md"
          disabled={
            selection.options().length === 0 &&
            selection.removing().length === 0
          }
          aria-label={t('emailAccounts.selectInbox', { inbox: label() })}
          title={label()}
          class="w-full min-w-0 justify-start gap-2 rounded-lg px-2 text-ink"
        >
          <Show
            when={selectedOption()}
            fallback={<AllInboxesAvatar options={selection.options()} />}
          >
            {(option) => <InboxOptionAvatar option={option()} class="size-5" />}
          </Show>
          <span class="min-w-0 flex-1 truncate text-left">{label()}</span>
          <CaretDownIcon aria-hidden="true" class="size-3.5 shrink-0" />
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-[var(--kb-popper-anchor-width)] max-w-80">
          <Dropdown.Group>
            <Dropdown.RadioGroup
              value={
                selectedOption()?.id ??
                (selection.isAll() ? ALL_INBOXES_ID : '')
              }
              onChange={(value) => {
                if (value === ALL_INBOXES_ID) selection.selectAll();
                else selection.select(value);
              }}
            >
              <Show when={selection.hasMultipleInboxes()}>
                <InboxRadioItem
                  value={ALL_INBOXES_ID}
                  icon={<AllInboxesAvatar options={selection.options()} />}
                >
                  {t('viewMenus.allInboxes')}
                </InboxRadioItem>
              </Show>
              <For each={selection.options()}>
                {(option) => (
                  <InboxRadioItem
                    value={option.id}
                    icon={<InboxOptionAvatar option={option} />}
                  >
                    <InboxOptionLabel option={option} />
                  </InboxRadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
            <RemovingInboxMenuItems selection={selection} />
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
      <div class="mt-1 border-t border-edge-divider pt-1">
        <Button
          variant="ghost"
          size="md"
          class="w-full justify-start gap-2 rounded-lg px-2 text-xs"
          onClick={selection.addInbox}
        >
          <PlusIcon class="size-4" />
          {t('viewMenus.connectAnotherAccount')}
        </Button>
      </div>
    </ViewSidebar.Section>
  );
}

function InboxAccountList(props: {
  selection: ReturnType<typeof useInboxSelection>;
  class?: string;
}) {
  const selection = props.selection;
  return (
    <div
      class={cn('flex shrink-0 flex-col gap-(--sidebar-row-gap)', props.class)}
    >
      <ViewSidebar.Nav
        aria-label={t('viewMenus.inboxes')}
        class="max-h-[calc(4*var(--sidebar-row-height)+3*var(--sidebar-row-gap))] overflow-y-auto overscroll-none touch:max-h-[calc(11rem+3*var(--sidebar-row-gap))]"
      >
        <Show when={selection.hasMultipleInboxes()}>
          <ViewSidebar.Item
            active={selection.isAll()}
            aria-current={selection.isAll() ? 'true' : undefined}
            {...pressHandlers(selection.selectAll)}
          >
            <ViewSidebar.Icon>
              <Show
                when={selection.isAll()}
                fallback={<TrayIcon class="size-4" />}
              >
                <CheckIcon class="size-4 text-accent" />
              </Show>
            </ViewSidebar.Icon>
            <span class="truncate">{t('viewMenus.allInboxes')}</span>
          </ViewSidebar.Item>
        </Show>
        <For each={selection.options()}>
          {(option) => (
            <ViewSidebar.Item
              active={selection.isSelected(option.id)}
              aria-current={
                selection.isSelected(option.id) ? 'true' : undefined
              }
              {...pressHandlers(() => selection.select(option.id))}
            >
              <ViewSidebar.Icon>
                <Show
                  when={selection.isSelected(option.id)}
                  fallback={
                    <InboxOptionAvatar option={option} class="size-5" />
                  }
                >
                  <CheckIcon class="size-4 text-accent" />
                </Show>
              </ViewSidebar.Icon>
              <InboxOptionLabel option={option} />
            </ViewSidebar.Item>
          )}
        </For>
        <For each={selection.removing()}>
          {(option) => {
            let label!: HTMLSpanElement;
            return (
              <Tooltip
                label={option.label}
                class="w-full"
                tabIndex={isTouchDevice() ? undefined : 0}
                measureTarget={() => label}
              >
                <ViewSidebar.Item
                  disabled
                  class="touch:h-auto touch:min-h-11 touch:py-2"
                >
                  <ViewSidebar.Icon>
                    <InboxOptionAvatar option={option} class="size-5" />
                  </ViewSidebar.Icon>
                  <span
                    ref={label}
                    class="min-w-0 flex-1 truncate touch:whitespace-normal touch:break-all"
                  >
                    {option.label}
                  </span>
                  <span class="shrink-0 text-xs">
                    {t('emailAccounts.removing')}
                  </span>
                </ViewSidebar.Item>
              </Tooltip>
            );
          }}
        </For>
      </ViewSidebar.Nav>
      <ViewSidebar.Item {...pressHandlers(selection.addInbox)}>
        <ViewSidebar.Icon>
          <PlusIcon class="size-4" />
        </ViewSidebar.Icon>
        <span class="truncate">{t('viewMenus.connectAnotherAccount')}</span>
      </ViewSidebar.Item>
    </div>
  );
}

/** A contained desktop account selector; touch keeps its existing inbox list. */
export function EmailInboxList(props: { class?: string }) {
  const selection = useInboxSelection();

  return (
    <Show
      when={!isTouchDevice()}
      fallback={<InboxAccountList selection={selection} class={props.class} />}
    >
      <InboxAccountGroup selection={selection} class={props.class} />
    </Show>
  );
}

/** Visible account scope beside the list title; clearing restores all inboxes. */
export function EmailInboxFilter(props: { class?: string }) {
  const selection = useInboxSelection();

  return (
    <Show when={selection.hasMultipleInboxes() && selection.selectedOption()}>
      {(selected) => (
        <div
          class={cn(
            'flex min-w-0 items-baseline gap-1 text-xs text-ink-muted',
            props.class
          )}
        >
          <span class="shrink-0">{t('emailAccounts.fromInbox')}</span>
          <Dropdown placement="bottom-start">
            <Dropdown.Trigger
              variant="ghost"
              size="sm"
              aria-label={t('emailAccounts.switchInbox', {
                inbox: selected().label,
              })}
              class="max-w-[min(16rem,30cqw)] text-sm font-semibold tracking-[-0.03em] text-ink @max-[720px]/view-shell:h-8 @max-[480px]/view-shell:max-w-[min(16rem,60cqw)]"
            >
              <span class="truncate">{selected().label}</span>
              <CaretDownIcon aria-hidden="true" class="size-3" />
            </Dropdown.Trigger>
            <Dropdown.Content class="min-w-56">
              <Dropdown.Group>
                <Dropdown.RadioGroup
                  value={selected().id}
                  onChange={(value) => {
                    if (value === ALL_INBOXES_ID) selection.selectAll();
                    else selection.select(value);
                  }}
                >
                  <InboxRadioItem
                    value={ALL_INBOXES_ID}
                    icon={<AllInboxesAvatar options={selection.options()} />}
                  >
                    {t('viewMenus.allInboxes')}
                  </InboxRadioItem>
                  <For each={selection.options()}>
                    {(option) => (
                      <InboxRadioItem
                        value={option.id}
                        icon={<InboxOptionAvatar option={option} />}
                      >
                        <InboxOptionLabel option={option} />
                      </InboxRadioItem>
                    )}
                  </For>
                </Dropdown.RadioGroup>
              </Dropdown.Group>
            </Dropdown.Content>
          </Dropdown>
        </div>
      )}
    </Show>
  );
}

/**
 * Icon-only trigger the narrow header falls back to while the sidebar is
 * collapsed; opens the same single-select list as a menu.
 */
export function EmailInboxMenu(props: { class?: string; grouped?: boolean }) {
  const selection = useInboxSelection();

  const radioValue = () =>
    selection.shownOption()?.id ??
    (selection.isAll() && selection.hasMultipleInboxes() ? ALL_INBOXES_ID : '');
  const label = selection.shownLabel;

  const onRadioChange = (value: string) => {
    if (value === ALL_INBOXES_ID) selection.selectAll();
    else selection.select(value);
  };

  return (
    <Show
      when={selection.hasMultipleInboxes() || selection.removing().length > 0}
    >
      <Dropdown placement="bottom-end">
        <Dropdown.Trigger
          as={props.grouped ? ButtonGroup.Button : Button}
          variant="ghost"
          size="icon-md"
          aria-label={t('emailAccounts.currentInbox', { inbox: label() })}
          tooltip={label()}
          class={cn('shrink-0', props.class)}
        >
          <span
            aria-hidden="true"
            class="inline-flex size-4 shrink-0 items-center justify-center"
          >
            <Show
              when={selection.shownOption()}
              fallback={<AllInboxesAvatar options={selection.options()} />}
            >
              {(option) => <InboxOptionAvatar option={option()} />}
            </Show>
          </span>
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-56">
          <Dropdown.Group>
            <Dropdown.RadioGroup value={radioValue()} onChange={onRadioChange}>
              <Show when={selection.hasMultipleInboxes()}>
                <InboxRadioItem
                  value={ALL_INBOXES_ID}
                  icon={<AllInboxesAvatar options={selection.options()} />}
                >
                  {t('viewMenus.allInboxes')}
                </InboxRadioItem>
              </Show>
              <For each={selection.options()}>
                {(option) => (
                  <InboxRadioItem
                    value={option.id}
                    icon={<InboxOptionAvatar option={option} />}
                  >
                    <InboxOptionLabel option={option} />
                  </InboxRadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
            <RemovingInboxMenuItems selection={selection} />
          </Dropdown.Group>
          <Dropdown.Group>
            <Dropdown.Item closeOnSelect onSelect={selection.addInbox}>
              <span
                aria-hidden="true"
                class="flex size-4 shrink-0 items-center justify-center"
              >
                <PlusIcon class="size-4" />
              </span>
              <span class="flex-1">{t('viewMenus.connectAnotherAccount')}</span>
            </Dropdown.Item>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    </Show>
  );
}

function InboxRadioItem(props: {
  value: string;
  icon?: JSX.Element;
  children: JSX.Element;
}) {
  return (
    <Dropdown.RadioItem closeOnSelect value={props.value}>
      <span
        aria-hidden="true"
        class="flex size-4 shrink-0 items-center justify-center [&_svg]:size-4"
      >
        {props.icon}
      </span>
      <span class="min-w-0 flex-1 truncate">{props.children}</span>
      <Dropdown.ItemIndicator>
        <CheckIcon class="size-3.5 text-accent" />
      </Dropdown.ItemIndicator>
    </Dropdown.RadioItem>
  );
}

/**
 * Inbox section of the mobile filter drawer; must render inside the drawer's
 * `Accordion`. Inboxes are checkboxes, as in the Filters menu; an alias
 * replaces the selection, and All inboxes clears it.
 */
export function EmailInboxDrawerSection(props: { value: string }) {
  const selection = useInboxSelection();

  return (
    <Show when={selection.hasMultipleInboxes()}>
      <MobileFilterDrawer.Section
        value={props.value}
        label={t('emailAccounts.inbox')}
        activeCount={selection.isAll() ? 0 : 1}
      >
        <div role="group" aria-label={t('emailAccounts.inbox')}>
          <MobileFilterDrawer.Option
            selectionMode="multiple"
            checked={selection.isAll()}
            onChange={selection.selectAll}
            icon={<TrayIcon class="size-4" />}
          >
            {t('viewMenus.allInboxes')}
          </MobileFilterDrawer.Option>
          <For each={selection.options()}>
            {(option) => (
              <MobileFilterDrawer.Option
                selectionMode="multiple"
                checked={selection.isSelected(option.id)}
                onChange={() => selection.toggle(option.id)}
                icon={<InboxOptionAvatar option={option} />}
              >
                <InboxOptionLabel option={option} />
              </MobileFilterDrawer.Option>
            )}
          </For>
        </div>
      </MobileFilterDrawer.Section>
    </Show>
  );
}
