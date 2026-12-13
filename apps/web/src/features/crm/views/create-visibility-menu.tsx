import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import LockIcon from '@icon/system/regular/lock.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Dropdown } from '@ui';
import { type JSX, Show } from 'solid-js';
import type { RecordPrivacy } from '../core/record-privacy';
import { privacyRefusalMessage } from '../primitives/record-privacy';

function visibilityLabel(visibility: RecordPrivacy) {
  return visibility === 'private'
    ? t('crmRecord.privateVisibility')
    : t('crmRecord.teamVisibility');
}

/**
 * Who sees a record being created, Team or Just me, in the words of the
 * record's own control. A person at a private company follows it, so they
 * show as Just me and Team says why it can't be chosen.
 */
export function CreateVisibilityMenu(props: {
  value: RecordPrivacy;
  inherited: boolean;
  disabled: boolean;
  onChange(visibility: RecordPrivacy): void;
}) {
  const shown = (): RecordPrivacy =>
    props.inherited ? 'private' : props.value;
  return (
    <Dropdown placement="bottom-start">
      <Dropdown.Trigger
        variant="outline"
        size="sm"
        class="max-w-full min-w-0 rounded-full"
        aria-label={t('crmRecord.privacyChoice', {
          choice: visibilityLabel(shown()),
        })}
        tooltip={t('crmRecord.privacyMenu')}
        disabled={props.disabled}
      >
        <Show
          when={shown() === 'private'}
          fallback={<UsersIcon class="size-3 shrink-0" />}
        >
          <LockIcon class="size-3 shrink-0" />
        </Show>
        <span class="truncate">{visibilityLabel(shown())}</span>
        <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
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
            inherited={props.inherited}
            icon={<UsersIcon class="size-4 shrink-0" />}
            onChoose={props.onChange}
          />
          <VisibilityChoice
            visibility="private"
            current={shown()}
            inherited={props.inherited}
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
