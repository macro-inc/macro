import { t } from '@app/lib/i18n';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import LockIcon from '@icon/system/regular/lock.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Dropdown } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createSignal,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import type { RecordPrivacy } from '../core/record-privacy';
import { privacyRefusalMessage } from '../primitives/record-privacy';

function visibilityLabel(visibility: RecordPrivacy) {
  return visibility === 'private'
    ? t('crmRecord.privateVisibility')
    : t('crmRecord.teamVisibility');
}

/**
 * What a new person's company says about who sees them, while it says
 * anything: not read yet, unreadable, or Just me, which the person follows.
 * No company, or a Team one, leaves the choice to the creator.
 */
export type NewRecordCompanyVisibility =
  | { kind: 'checking' }
  | { kind: 'failed'; retry(): void }
  | { kind: 'private' };

/**
 * Who sees a record being created, Team or Just me, in the words of the
 * record's own control. A person at a private company follows it, so they
 * show as Just me and Team says why it can't be chosen. Until the company's
 * visibility is read the control claims neither and doesn't open; a failed
 * read says so and reads again when pressed. It stays one button throughout,
 * so focus stays on it.
 */
export function CreateVisibilityMenu(props: {
  value: RecordPrivacy;
  company?: NewRecordCompanyVisibility;
  disabled: boolean;
  onChange(visibility: RecordPrivacy): void;
  onOpenChange?: (open: boolean) => void;
}) {
  const [open, setOpenSignal] = createSignal(false);
  const setOpen = (next: boolean) => {
    setOpenSignal(next);
    props.onOpenChange?.(next);
  };
  // A menu removed while open is closed for whoever follows it.
  onCleanup(() => open() && props.onOpenChange?.(false));
  const inherited = () => props.company?.kind === 'private';
  const checking = () => props.company?.kind === 'checking';
  const failed = () =>
    props.company?.kind === 'failed' ? props.company : undefined;
  const shown = (): RecordPrivacy => (inherited() ? 'private' : props.value);
  const label = () => {
    if (checking()) return t('crmRecord.privacyLoading');
    const choice = failed()
      ? t('crmRecord.privacyLoadFailed')
      : visibilityLabel(shown());
    return t('crmRecord.privacyChoice', { choice });
  };
  return (
    <Dropdown
      placement="bottom-start"
      open={open()}
      onOpenChange={(next) => {
        if (!next) return setOpen(false);
        const unread = failed();
        if (unread) return unread.retry();
        if (!checking()) setOpen(true);
      }}
    >
      <Dropdown.Trigger
        variant="outline"
        size="sm"
        class="max-w-full min-w-0 rounded-full"
        aria-label={label()}
        tooltip={t('crmRecord.privacyMenu')}
        disabled={props.disabled}
        // Not `disabled`, which would drop focus from a control that is
        // only waiting for its answer.
        aria-busy={checking() || undefined}
        aria-disabled={checking() || undefined}
        data-disabled={checking() ? '' : undefined}
      >
        <Switch
          fallback={
            <>
              <Show
                when={shown() === 'private'}
                fallback={<UsersIcon class="size-3 shrink-0" />}
              >
                <LockIcon class="size-3 shrink-0" />
              </Show>
              <span class="truncate">{visibilityLabel(shown())}</span>
              <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
            </>
          }
        >
          <Match when={checking()}>
            <Skeleton.Root label={t('crmRecord.privacyLoading')}>
              <Skeleton.Line size="sm" width={56} />
            </Skeleton.Root>
            <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
          </Match>
          <Match when={failed()}>
            <ArrowCounterClockwiseIcon class="size-3 shrink-0" />
            <span class="truncate">{t('crmRecord.privacyLoadFailed')}</span>
          </Match>
        </Switch>
      </Dropdown.Trigger>
      <Dropdown.Content
        class="min-w-56 max-w-80 touch:max-w-[calc(100vw-32px)]"
        aria-label={t('crmRecord.privacyMenu')}
      >
        <Dropdown.Group>
          <Dropdown.GroupLabel>
            {t('crmRecord.privacyMenu')}
          </Dropdown.GroupLabel>
          <VisibilityChoice
            visibility="team"
            current={shown()}
            inherited={inherited()}
            icon={<UsersIcon class="size-4 shrink-0" />}
            onChoose={props.onChange}
          />
          <VisibilityChoice
            visibility="private"
            current={shown()}
            inherited={inherited()}
            icon={<LockIcon class="size-4 shrink-0" />}
            onChoose={props.onChange}
          />
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

function VisibilityChoice(props: {
  visibility: RecordPrivacy;
  current: RecordPrivacy;
  inherited: boolean;
  icon: JSX.Element;
  onChoose(visibility: RecordPrivacy): void;
}) {
  const current = () => props.current === props.visibility;
  return (
    <Dropdown.Item
      role="menuitemradio"
      aria-checked={current()}
      disabledReason={
        props.inherited && !current()
          ? privacyRefusalMessage('inherited')
          : undefined
      }
      onSelect={() => props.onChoose(props.visibility)}
    >
      {props.icon}
      <span class="min-w-0 flex-1 truncate">
        {visibilityLabel(props.visibility)}
      </span>
      <Show when={current()}>
        <CheckIcon class="size-3.5 shrink-0 text-ink-muted" />
      </Show>
    </Dropdown.Item>
  );
}
