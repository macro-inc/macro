import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { useChannelDirectory } from '@core/context/channels';
import { fireAndForget } from '@core/util/fireAndForget';
import { createFreshSearch, NAME_MATCH_RANKING } from '@core/util/freshSort';
import HashIcon from '@icon/system/regular/hash.svg';
import LockIcon from '@icon/system/regular/lock-simple.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { Popover } from '@kobalte/core/popover';
import type { DirectoryChannel } from '@queries/channel/directory-core';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import {
  Button,
  Checkbox,
  Dialog,
  InlineCheckbox,
  Input,
  type ManagedDialogProps,
  type OpenDialogOptions,
  openDialog,
  Surface,
} from '@ui';
import {
  createMemo,
  createSignal,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { Virtualizer } from 'virtua/solid';

const searchChannels = createFreshSearch<DirectoryChannel>({
  config: {
    ...NAME_MATCH_RANKING,
    fuzzyWeight: 1,
    timeWeight: 0,
    brevityWeight: 0,
  },
  getName: (channel) => channel.name ?? '',
  getTimestamp: (channel) => ({ updatedAt: channel.updatedAt }),
});

const BY_NAME = new Intl.Collator();

export type SectionChannelsPickerProps = {
  label: ChannelLabel;
  presentation?: 'sheet';
  onConfirm: (channelIds: string[]) => Promise<string[]>;
  onClose: () => void;
};

/** Select additions only; membership removal stays in the channel's section menu. */
export function SectionChannelsPicker(props: SectionChannelsPickerProps) {
  const directory = useChannelDirectory();
  const [search, setSearch] = createSignal('');
  const [selected, setSelected] = createSignal<string[]>([]);
  const [added, setAdded] = createSignal<string[]>([]);
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal('');

  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  // The joined channels so far; a cold directory lists more as it fills. An
  // account can have tens of thousands, so this list is only ever walked here
  // and rendered windowed.
  const available = createMemo(() => {
    const excluded = new Set([...props.label.channelIds, ...added()]);
    return directory
      .channels()
      .filter((channel) => {
        if (excluded.has(channel.id)) return false;

        if (props.label.teamId) {
          return (
            channel.channelType === 'team' &&
            channel.teamId === props.label.teamId
          );
        }

        return (
          channel.channelType === 'team' ||
          channel.channelType === 'public' ||
          channel.channelType === 'private'
        );
      })
      .sort((left, right) =>
        BY_NAME.compare(left.name ?? '', right.name ?? '')
      );
  });
  const visible = createMemo(() =>
    searchChannels(available(), search()).map((result) => result.item)
  );
  const chosen = () => {
    const picked = new Set(selected());
    return available()
      .filter((channel) => picked.has(channel.id))
      .map((channel) => channel.id);
  };

  // The list unmounts rows scrolled out of range; the focused row stays
  // mounted so its focus, and Space to toggle it, survive scrolling away.
  const [focusedId, setFocusedId] = createSignal<string>();
  const focusedIndex = createMemo(() => {
    const id = focusedId();
    if (!id) return -1;

    return visible().findIndex((channel) => channel.id === id);
  });
  const trackFocus = (id: string) => ({
    onFocusIn: () => setFocusedId(id),
    onFocusOut: () =>
      setFocusedId((current) => (current === id ? undefined : current)),
  });

  const toggleChannel = (id: string, checked: boolean) => {
    setSelected((current) => {
      if (checked) {
        return current.includes(id) ? current : [...current, id];
      }

      return current.filter((selectedId) => selectedId !== id);
    });
  };

  const submit = async () => {
    const ids = chosen();

    if (saving() || ids.length === 0) {
      return;
    }

    setSaving(true);
    setError('');

    try {
      const failed = await props.onConfirm(ids);

      if (disposed) {
        return;
      }

      if (failed.length === 0) {
        props.onClose();
        return;
      }

      setAdded((previous) => [
        ...previous,
        ...ids.filter((id) => !failed.includes(id)),
      ]);
      setSelected(failed.filter((id, index) => failed.indexOf(id) === index));
      setError(
        t('channelSections.addChannelsFailed', { count: failed.length })
      );
    } catch {
      if (!disposed) {
        setError(t('channelSections.unavailable'));
      }
    } finally {
      if (!disposed) {
        setSaving(false);
      }
    }
  };

  const channelFace = (channel: DirectoryChannel) => (
    <>
      <Show
        when={channel.channelType === 'private'}
        fallback={<HashIcon class="size-4 shrink-0 text-ink-muted" />}
      >
        <LockIcon class="size-4 shrink-0 text-ink-muted" />
      </Show>
      <span class="truncate">
        {channel.name ?? t('channelSections.unnamedChannel')}
      </span>
    </>
  );

  const body = () => (
    <>
      <Show
        when={props.presentation === 'sheet'}
        fallback={
          <div class="flex h-10 w-full shrink-0 items-center gap-2 border-b border-edge-muted px-3 focus-within:ring-2 focus-within:ring-edge-muted">
            <SearchIcon class="size-4 shrink-0 text-ink-muted" />
            <Input
              variant="bare"
              class="h-full rounded-none border-0 px-0 focus-visible:ring-0"
              type="text"
              aria-label={t('channelSections.searchChannels')}
              placeholder={t('channelSections.searchChannels')}
              value={search()}
              onInput={(event) => setSearch(event.currentTarget.value)}
              readOnly={saving()}
            />
          </div>
        }
      >
        <div class="flex shrink-0 flex-col gap-2 px-5 pt-4 pb-3">
          <Input
            type="text"
            aria-label={t('channelSections.searchChannels')}
            placeholder={t('channelSections.searchChannels')}
            value={search()}
            onInput={(event) => setSearch(event.currentTarget.value)}
            readOnly={saving()}
          />
        </div>
      </Show>
      <div
        class="min-h-0 flex-1 overflow-y-auto px-3"
        aria-busy={!directory.complete()}
      >
        <Virtualizer
          data={visible()}
          itemSize={props.presentation === 'sheet' ? 44 : 36}
          keepMounted={focusedIndex() >= 0 ? [focusedIndex()] : undefined}
        >
          {(channel) => (
            <Show
              when={props.presentation === 'sheet'}
              fallback={
                <Checkbox
                  {...trackFocus(channel.id)}
                  class="flex w-full gap-2 rounded-lg px-2 py-2 hover:bg-hover"
                  checked={selected().includes(channel.id)}
                  disabled={saving()}
                  onChange={(checked) => toggleChannel(channel.id, checked)}
                >
                  <Checkbox.Control />
                  <Checkbox.Label class="flex min-w-0 flex-1 items-center gap-2 text-sm">
                    {channelFace(channel)}
                  </Checkbox.Label>
                </Checkbox>
              }
            >
              <button
                {...trackFocus(channel.id)}
                type="button"
                role="checkbox"
                aria-checked={selected().includes(channel.id)}
                disabled={saving()}
                class="flex min-h-11 w-full items-center gap-2 rounded-lg px-2 py-2 text-left text-sm disabled:opacity-50"
                onPointerDown={(event) => event.preventDefault()}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() =>
                  toggleChannel(channel.id, !selected().includes(channel.id))
                }
              >
                <InlineCheckbox checked={selected().includes(channel.id)} />
                {channelFace(channel)}
              </button>
            </Show>
          )}
        </Virtualizer>
        {/* A cold directory lists the channels it has while it fills. */}
        <Switch>
          <Match when={directory.failed()}>
            <div class="flex items-center justify-between gap-2 px-2 py-3 text-xs text-ink-muted">
              {t('channelSections.channelsUnavailable')}
              <Button
                variant="ghost"
                size="sm"
                onClick={() => directory.retry()}
              >
                {t('channelSections.retry')}
              </Button>
            </div>
          </Match>
          <Match when={!directory.complete()}>
            <p class="px-2 py-4 text-sm text-ink-muted">
              {t('channelSections.loadingChannels')}
            </p>
          </Match>
          <Match when={visible().length === 0}>
            <p class="px-2 py-4 text-sm text-ink-muted">
              {search().trim()
                ? t('channelSections.noMatchingChannels')
                : t('channelSections.noChannelsToAdd')}
            </p>
          </Match>
        </Switch>
      </div>
      <Show when={error()}>
        <p role="alert" class="px-5 pt-3 text-xs text-failure">
          {error()}
        </p>
      </Show>
    </>
  );

  return (
    <form
      class="flex min-h-0 flex-col"
      classList={{
        'flex-1': props.presentation === 'sheet',
        'max-h-[min(30rem,65dvh)]': props.presentation !== 'sheet',
      }}
      onSubmit={(event) => {
        event.preventDefault();
        fireAndForget(submit(), 'channels-view');
      }}
      aria-busy={saving()}
    >
      <Show
        when={props.presentation === 'sheet'}
        fallback={
          <>
            {body()}
            <div class="flex shrink-0 justify-end gap-2 px-5 py-3">
              <Button
                type="button"
                variant="ghost"
                disabled={saving()}
                onClick={props.onClose}
              >
                {t('channelSections.cancel')}
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={saving() || chosen().length === 0}
              >
                {saving()
                  ? t('channelSections.saving')
                  : t('channelSections.addSelectedChannels', {
                      count: chosen().length,
                    })}
              </Button>
            </div>
          </>
        }
      >
        <PickerSheet.Header
          title={t('channelSections.addChannels')}
          doneDisabled={saving() || chosen().length === 0}
          onDone={() => fireAndForget(submit(), 'channels-view')}
        />
        <PickerSheet.Body>{body()}</PickerSheet.Body>
      </Show>
    </form>
  );
}

/** The picker beside a section's heading or empty state, which anchors it. */
export function SectionChannelsPopover(
  props: Omit<SectionChannelsPickerProps, 'presentation'> & {
    open: boolean;
    children: JSX.Element;
  }
) {
  return (
    <Popover
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      placement="right-start"
      gutter={8}
      modal={false}
      fitViewport
    >
      <Popover.Anchor as="div">{props.children}</Popover.Anchor>
      <Popover.Portal>
        <Popover.Content class="menu-surface z-action-menu w-80 max-w-[calc(100vw-1rem)] outline-none">
          <Popover.Title class="sr-only">
            {t('channelSections.addChannels')}
          </Popover.Title>
          <SectionChannelsPicker
            label={props.label}
            onConfirm={props.onConfirm}
            onClose={props.onClose}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

function SectionChannelsDialog(
  props: Omit<SectionChannelsPickerProps, 'onClose'> & ManagedDialogProps
) {
  const [saving, setSaving] = createSignal(false);

  const onConfirm = async (channelIds: string[]) => {
    setSaving(true);
    try {
      return await props.onConfirm(channelIds);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (!saving()) {
          props.onOpenChange(open);
        }
      }}
      class="w-[min(36rem,90vw)]"
      visibleScrim
    >
      <Surface
        depth={2}
        class="flex max-h-[min(30rem,65dvh)] flex-col overflow-hidden rounded-xl text-ink"
      >
        <Dialog.Title class="sr-only">
          {t('channelSections.addChannelsTo', { name: props.label.name })}
        </Dialog.Title>
        <Dialog.Description class="sr-only">
          {props.label.teamId
            ? t('channelSections.addSharedChannelsHint')
            : t('channelSections.addPersonalChannelsHint')}
        </Dialog.Description>
        <SectionChannelsPicker
          label={props.label}
          onConfirm={onConfirm}
          onClose={() => props.onOpenChange(false)}
        />
      </Surface>
    </Dialog>
  );
}

export async function promptSectionChannels(
  props: Omit<SectionChannelsPickerProps, 'onClose'>,
  options?: OpenDialogOptions
): Promise<void> {
  const handle = openDialog(SectionChannelsDialog, props, options);
  await handle.closed;
}
