import { t } from '@app/lib/i18n';
import { ScrollIndicators } from '@core/component/VerticalScrollIndicators';
import { Popover } from '@kobalte/core/popover';
import InfoIcon from '@phosphor/info.svg';
import {
  Button,
  Checkbox,
  ConfirmDialog,
  Dialog,
  Input,
  type ManagedDialogProps,
} from '@ui';
import { createSignal, type JSX, Show } from 'solid-js';
import { SAVED_VIEW_NAME_MAX_LENGTH } from '../core/saved-view';

type FormStatus = Pick<ManagedDialogProps, 'onOpenChange'> & {
  pending: boolean;
  error?: string;
};

function SharingInfo() {
  const [open, setOpen] = createSignal(false);
  const [trigger, setTrigger] = createSignal<HTMLButtonElement>();
  const closeOnEscape = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || !open()) return;
    // Keep Escape from also dismissing the containing mobile drawer.
    event.preventDefault();
    event.stopPropagation();
    setOpen(false);
  };
  return (
    <Popover open={open()} onOpenChange={setOpen} modal={false} placement="top">
      <Popover.Trigger
        ref={setTrigger}
        as={Button}
        variant="ghost"
        size="icon-xs"
        aria-label={t('savedViews.aboutSharing')}
        tooltip={{
          content: t('savedViews.sharingDescription'),
          disabled: open(),
        }}
        onKeyDown={closeOnEscape}
      >
        <InfoIcon class="size-3.5" />
      </Popover.Trigger>
      <Popover.Portal
        mount={trigger()?.closest<HTMLElement>('.portal-scope') ?? undefined}
      >
        <Popover.Content
          class="menu-surface z-action-menu max-w-72 p-3 text-xs outline-none"
          onKeyDown={closeOnEscape}
        >
          <Popover.Title class="sr-only">
            {t('savedViews.aboutSharing')}
          </Popover.Title>
          <Popover.Description>
            {t('savedViews.sharingDescription')}
          </Popover.Description>
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

export function SavedViewForm(
  props: FormStatus & {
    name: string;
    sharedTeamId?: string | null;
    title?: string;
    submitLabel?: string;
    summary?: JSX.Element;
    /** A consumer's note under the name, such as another way to make the view. */
    hint?: JSX.Element;
    /** Consumer-owned controls for the definition itself, after the name. */
    fields?: JSX.Element;
    /** A consumer's reason the definition cannot be saved yet. */
    invalid?: boolean;
    team?: { id: string; name: string };
    onSave: (name: string, team: string | null) => void;
    onChange?: (fields: { name: string; sharedTeamId: string | null }) => void;
  }
) {
  const [name, setName] = createSignal(props.name);
  const [shared, setShared] = createSignal(Boolean(props.sharedTeamId));
  const [body, setBody] = createSignal<HTMLDivElement>();
  const changed = () =>
    props.onChange?.({
      name: name(),
      sharedTeamId: shared()
        ? (props.sharedTeamId ?? props.team?.id ?? null)
        : null,
    });
  return (
    // The body scrolls as one, the name included; the actions stay in reach.
    <form
      class="flex max-h-[calc(100dvh-2rem)] flex-col mobile:max-h-none"
      onSubmit={(event) => {
        event.preventDefault();
        props.onSave(
          name().trim(),
          shared() ? (props.sharedTeamId ?? props.team?.id ?? null) : null
        );
      }}
    >
      {/* Scrollbars are hidden app-wide, so edge fades show there is more. */}
      <div class="relative flex min-h-0 flex-col">
        <ScrollIndicators
          scrollRef={body}
          appearance="gradient"
          gradientColor="dialog"
          class="h-10"
        />
        <div
          ref={setBody}
          class="flex min-h-0 flex-col gap-5 overflow-y-auto p-6 pb-4 mobile:overflow-visible"
        >
          <Dialog.Title class="text-lg font-medium wrap-anywhere">
            {props.title ?? t('viewMenus.saveView')}
          </Dialog.Title>
          <label class="flex flex-col gap-2 text-sm">
            {t('savedViews.name')}
            <Input
              value={name()}
              // Select the prefilled name so typing replaces it.
              onFocus={(event) => event.currentTarget.select()}
              onInput={(event) => {
                setName(event.currentTarget.value);
                changed();
              }}
              maxLength={SAVED_VIEW_NAME_MAX_LENGTH}
              required
              disabled={props.pending}
              placeholder={t('savedViews.namePlaceholder')}
            />
          </label>
          {props.hint}
          {props.fields}
          <Show when={props.summary}>
            <div class="flex flex-col gap-2 text-xs text-ink-muted">
              {props.summary}
            </div>
          </Show>
          <Show when={props.team || props.sharedTeamId}>
            <div class="flex items-center gap-1.5">
              <Checkbox
                checked={shared()}
                onChange={(value) => {
                  setShared(value);
                  changed();
                }}
                disabled={props.pending}
              >
                <Checkbox.Control />
                <Checkbox.Label>
                  {props.sharedTeamId && props.sharedTeamId !== props.team?.id
                    ? t('savedViews.shareWithTeam')
                    : t('savedViews.shareWithNamedTeam', {
                        team: props.team?.name ?? '',
                      })}
                </Checkbox.Label>
              </Checkbox>
              <SharingInfo />
            </div>
          </Show>
          <Show when={props.error}>
            <p role="alert" class="text-sm text-failure-ink">
              {props.error}
            </p>
          </Show>
        </div>
      </div>
      <div class="flex shrink-0 justify-end gap-2 px-6 pt-2 pb-6">
        <Button
          variant="ghost"
          disabled={props.pending}
          onClick={() => props.onOpenChange(false)}
        >
          {t('common.cancel')}
        </Button>
        <Button
          type="submit"
          variant="primary"
          disabled={props.pending || props.invalid || !name().trim()}
        >
          {props.pending
            ? t('savedViews.saving')
            : (props.submitLabel ?? t('viewMenus.saveView'))}
        </Button>
      </div>
    </form>
  );
}

export function DeleteSavedViewConfirmation(
  props: ManagedDialogProps &
    FormStatus & {
      name: string;
      /** What deleting affects, in the consumer's terms. */
      description?: string;
      onDelete: () => void;
    }
) {
  return (
    <ConfirmDialog
      open={props.open}
      onOpenChange={(open) => {
        if (!props.pending) props.onOpenChange(open);
      }}
      title={
        <span class="wrap-anywhere">
          {t('savedViews.deleteTitle', { name: props.name })}
        </span>
      }
      body={
        <>
          <p>{props.description ?? t('savedViews.deleteDescription')}</p>
          <Show when={props.error}>
            <p role="alert">{props.error}</p>
          </Show>
        </>
      }
      confirmLabel={t('viewMenus.deleteView')}
      tone="danger"
      pending={props.pending}
      onConfirm={props.onDelete}
    />
  );
}
