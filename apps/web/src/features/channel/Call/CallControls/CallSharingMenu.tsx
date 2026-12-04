import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import CaretUp from '@icon/system/regular/caret-up.svg';
import Hash from '@icon/system/regular/hash.svg';
import Lock from '@icon/system/regular/lock-simple.svg';
import Users from '@icon/system/regular/users-three.svg';
import { Button, Dropdown, SingleSelectCheck, Tooltip } from '@ui';
import {
  type Component,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { CallMoreMenu } from '../components/CallMoreMenu';
import {
  RecordingStatusDot,
  recordingStatusText,
} from '../components/RecordingStatus';
import type { CallRecordingStatus } from '../primitives/create-call-recording';
import { createRecordingNotice } from '../primitives/create-recording-notice';
import { CallSettingsMenu } from './CallSettingsMenu';

/** Where the call's recording, transcript and summary go once it ends. */
type SharingMode = 'team' | 'channel' | 'private';

type SharingOption = {
  value: 'team' | 'private';
  label: string;
  description: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
};

/** Who gets the call once it ends, and changing it. */
export type CallSharing = {
  sharedWithTeam: boolean;
  disabled: boolean;
  onToggle: () => void;
  /** Present only when the discussion is authorized through this channel. */
  channelName?: string;
};

/** Stands in where nobody may change the sharing; its choices never render. */
const NO_SHARING: CallSharing = {
  sharedWithTeam: false,
  disabled: true,
  onToggle: () => undefined,
};

function sharingMode(sharing: CallSharing): SharingMode {
  if (sharing.sharedWithTeam) return 'team';
  return sharing.channelName ? 'channel' : 'private';
}

function sharingIcon(mode: SharingMode) {
  return match(mode)
    .with('team', () => Users)
    .with('channel', () => Hash)
    .with('private', () => Lock)
    .exhaustive();
}

/** The destination as a choice: Share with team, Share with channel or Keep private. */
function destinationLabel(mode: SharingMode) {
  return match(mode)
    .with('team', () => t('calls.shareWithTeam'))
    .with('channel', () => t('calls.shareWithChannel'))
    .with('private', () => t('calls.keepPrivate'))
    .exhaustive();
}

function SharingOptionContent(props: {
  option: SharingOption;
  descriptionId: string;
  selected: boolean;
}) {
  return (
    <>
      <Dynamic
        component={props.option.icon}
        class="mt-0.5 size-4 shrink-0 self-start"
      />
      <div class="min-w-0 flex-1">
        <span class="block">{props.option.label}</span>
        <span id={props.descriptionId} class="block text-xs text-ink-muted">
          {props.option.description}
        </span>
      </div>
      <span class="mt-1 size-3 shrink-0 self-start" aria-hidden="true">
        <SingleSelectCheck active={props.selected} />
      </span>
    </>
  );
}

/**
 * The After the call ends choices, as a desktop menu group and a phone drawer
 * section; choosing one closes the menu through `onClose`.
 */
function createSharingChoices(sharing: () => CallSharing, onClose: () => void) {
  const id = createUniqueId();
  const selected = () => (sharing().sharedWithTeam ? 'team' : 'private');
  const options = (): SharingOption[] => {
    const channel = sharing().channelName;
    return [
      {
        value: 'team',
        label: t('calls.shareWithTeam'),
        description: t('calls.creatorTeamDescription'),
        icon: Users,
      },
      {
        value: 'private',
        label: channel ? t('calls.shareWithChannel') : t('calls.keepPrivate'),
        description: channel
          ? t('calls.channelOnlyDescription', { channel })
          : t('calls.privateDescription'),
        icon: channel ? Hash : Lock,
      },
    ];
  };
  const select = (value: string) => {
    if (sharing().disabled) return;
    if (value !== selected()) sharing().onToggle();
    onClose();
  };

  const MenuGroup = () => (
    <Dropdown.Group>
      <Dropdown.GroupLabel>{t('calls.afterCallEnds')}</Dropdown.GroupLabel>
      <Dropdown.RadioGroup value={selected()} onChange={select}>
        <For each={options()}>
          {(option) => (
            <Dropdown.RadioItem
              value={option.value}
              textValue={option.label}
              aria-label={option.label}
              aria-describedby={`${id}-${option.value}`}
              disabled={sharing().disabled}
            >
              <SharingOptionContent
                option={option}
                descriptionId={`${id}-${option.value}`}
                selected={selected() === option.value}
              />
            </Dropdown.RadioItem>
          )}
        </For>
      </Dropdown.RadioGroup>
    </Dropdown.Group>
  );
  const DrawerSection = () => (
    <MobileDrawer.Section
      role="radiogroup"
      aria-label={t('calls.afterCallEnds')}
    >
      <For each={options()}>
        {(option) => (
          <MobileDrawer.Item
            role="radio"
            aria-label={option.label}
            aria-describedby={`${id}-${option.value}`}
            aria-checked={selected() === option.value}
            disabled={sharing().disabled}
            onClick={() => select(option.value)}
          >
            <SharingOptionContent
              option={option}
              descriptionId={`${id}-${option.value}`}
              selected={selected() === option.value}
            />
          </MobileDrawer.Item>
        )}
      </For>
    </MobileDrawer.Section>
  );
  return { MenuGroup, DrawerSection };
}

/** Call sharing inside the phone island and quick controls: the mode's icon, its short name and a caret. */
export function CallSharingMenu(
  props: CallSharing & {
    onOpenChange: (open: boolean) => void;
    compact?: boolean;
    size?: 'md' | 'lg';
  }
) {
  const [open, setOpen] = createSignal(false);
  const setMenuOpen = (open: boolean) => {
    setOpen(open);
    props.onOpenChange(open);
  };
  const choices = createSharingChoices(
    () => props,
    () => setMenuOpen(false)
  );
  const label = () =>
    match(sharingMode(props))
      .with('team', () => t('calls.team'))
      .with('channel', () => t('calls.channel'))
      .with('private', () => t('calls.private'))
      .exhaustive();

  return (
    <CallSettingsMenu
      title={t('calls.afterCallEnds')}
      open={open()}
      onOpenChange={setMenuOpen}
      trigger={(triggerProps) => (
        <Button
          {...triggerProps}
          size={props.size ?? (props.compact ? 'md' : 'lg')}
          variant="secondary"
          aria-label={t('calls.sharingLabel', { mode: label() })}
          disabled={props.disabled}
          tooltip={{
            content: t('calls.sharingLabel', { mode: label() }),
            placement: 'top',
            disabled: open(),
          }}
        >
          <Dynamic component={sharingIcon(sharingMode(props))} class="size-4" />
          <Show when={!props.compact}>
            <span class="not-mobile:@max-[36rem]/call-stage:hidden">
              {label()}
            </span>
            <CaretUp class="size-3" />
          </Show>
        </Button>
      )}
      mobileContent={<choices.DrawerSection />}
    >
      <choices.MenuGroup />
    </CallSettingsMenu>
  );
}

/**
 * The call's recording at the start of the desktop control bar, shown to
 * everyone while the call is (or was) recorded. A steady red dot, then where
 * the recording goes (Share with team, Share with channel or Keep private) for
 * whoever may change it, or Recording for everyone else; once stopped, a grey
 * dot and Recording stopped for as long as it is stopped; once its owner
 * deleted it, Recording deleted for a moment and then Not recording. For
 * anyone who may change something its caret opens a menu: the After the call
 * ends choices, and the owner's Stop recording or Resume recording beside
 * Stop and delete recording, or Start recording after a delete. `iconOnly` leaves the
 * name to the tooltip and accessible name where the row has no room for it;
 * a compact bar keeps only the dot, as its other menus drop their carets.
 */
export function CallRecordingPill(props: {
  status: CallRecordingStatus;
  /** Present for someone who may change where the call goes. */
  sharing?: CallSharing;
  /** Given only to someone who may stop the recording. */
  onStop?: () => void;
  /** Given only to someone who may resume it, or start it after a delete. */
  onResume?: () => void;
  /** Given only to someone who may stop it and delete what it recorded. */
  onDiscard?: () => void;
  /**
   * The owner's own stop or resume shows before the server said it
   * happened: the pill already says what it will be, and waits.
   */
  pending?: boolean;
  onOpenChange: (open: boolean) => void;
  compact?: boolean;
  iconOnly?: boolean;
}) {
  const [open, setOpen] = createSignal(false);
  const setMenuOpen = (open: boolean) => {
    if (open && menuEmpty()) return;
    setOpen(open);
    props.onOpenChange(open);
  };
  // A change says so for a moment, as on the phone's chip.
  const notice = createRecordingNotice(
    () => props.status,
    () => props.pending === true
  );
  // While the owner's change waits, its menu offers no other.
  const canStop = () =>
    props.status === 'recording' && !!props.onStop && !props.pending;
  const canResume = () =>
    props.status === 'stopped' && !!props.onResume && !props.pending;
  const canStart = () =>
    props.status === 'discarded' && !!props.onResume && !props.pending;
  const canDelete = () =>
    (props.status === 'recording' || props.status === 'stopped') &&
    !!props.onDiscard &&
    !props.pending;
  const canChange = () => canStop() || canResume() || canStart() || canDelete();
  const owner = () => !!props.onStop || !!props.onResume || !!props.onDiscard;
  const hasMenu = () => !!props.sharing || owner();
  /** Nothing to choose right now: the owner's change is still on its way. */
  const menuEmpty = () => !props.sharing && !canChange();
  const destination = () =>
    props.sharing ? destinationLabel(sharingMode(props.sharing)) : undefined;
  const label = () => {
    const status = props.status;
    if (status === 'off' || (status === 'recording' && !notice()))
      return destination() ?? t('calls.recording');
    return recordingStatusText(status, notice());
  };
  const name = () => {
    const mode = destination();
    return match(props.status)
      .with('recording', () =>
        mode
          ? t('calls.recordingSharingLabel', { mode })
          : t('calls.recordingDescription')
      )
      .with('stopped', () =>
        mode
          ? t('calls.recordingStoppedSharingLabel', { mode })
          : t('calls.recordingStoppedDescription')
      )
      .with('discarded', () =>
        mode
          ? t('calls.notRecordingSharingLabel', { mode })
          : t('calls.notRecordingDescription')
      )
      .with('off', () => t('calls.sharingLabel', { mode: mode ?? '' }))
      .exhaustive();
  };
  const Mark = () => (
    <Show
      when={props.status === 'off' && props.sharing}
      fallback={
        <Show when={props.status !== 'off' && props.status}>
          {(status) => (
            <RecordingStatusDot
              status={status()}
              pending={props.pending}
              class="size-3"
            />
          )}
        </Show>
      }
    >
      {(sharing) => (
        <Dynamic
          component={sharingIcon(sharingMode(sharing()))}
          class="size-4"
        />
      )}
    </Show>
  );
  const choices = createSharingChoices(
    () => props.sharing ?? NO_SHARING,
    () => setMenuOpen(false)
  );

  return (
    <Show when={props.status !== 'off' || props.sharing}>
      <Switch>
        <Match when={hasMenu()}>
          <CallSettingsMenu
            title={t('calls.afterCallEnds')}
            open={open()}
            onOpenChange={setMenuOpen}
            trigger={(triggerProps) => (
              <Button
                {...triggerProps}
                data-call-recording-pill={props.status}
                size={props.compact ? 'icon-md' : 'lg'}
                variant="secondary"
                aria-label={name()}
                disabled={
                  !props.pending &&
                  (!props.sharing || props.sharing.disabled) &&
                  !canChange()
                }
                aria-busy={props.pending}
                // Not `disabled` while the owner's change waits: the pill
                // keeps its full ink, with a spinner for its dot.
                aria-disabled={props.pending && menuEmpty()}
                tooltip={{
                  content: name(),
                  placement: 'top',
                  disabled: open(),
                }}
              >
                <Mark />
                <Show when={!props.compact && !props.iconOnly}>
                  <span>{label()}</span>
                </Show>
                <Show when={!props.compact}>
                  <CaretUp
                    class="size-3 transition-transform duration-200 ease-out motion-reduce:transition-none"
                    classList={{ 'rotate-180': open() }}
                  />
                </Show>
              </Button>
            )}
            mobileContent={
              <Show when={props.sharing}>
                <choices.DrawerSection />
              </Show>
            }
          >
            <Show when={props.sharing}>
              <choices.MenuGroup />
            </Show>
            <Show when={canChange()}>
              <Dropdown.Group>
                <CallMoreMenu.StopRecording
                  canStop={canStop()}
                  onSelect={() => props.onStop?.()}
                />
                <CallMoreMenu.ResumeRecording
                  canResume={canResume()}
                  onSelect={() => props.onResume?.()}
                />
                <CallMoreMenu.StartRecording
                  canStart={canStart()}
                  onSelect={() => props.onResume?.()}
                />
                <CallMoreMenu.DeleteRecording
                  canDelete={canDelete()}
                  onSelect={() => props.onDiscard?.()}
                />
              </Dropdown.Group>
            </Show>
          </CallSettingsMenu>
        </Match>
        <Match when={true}>
          <Tooltip label={name()} placement="top">
            <span
              data-call-recording-pill={props.status}
              role="status"
              aria-label={name()}
              class="inline-flex shrink-0 items-center gap-2 rounded-full text-sm font-medium text-ink"
              classList={{
                'h-10 px-4': !props.compact,
                'size-8 justify-center': props.compact,
              }}
            >
              <Mark />
              <Show when={!props.compact && !props.iconOnly}>
                <span>{label()}</span>
              </Show>
            </span>
          </Tooltip>
        </Match>
      </Switch>
    </Show>
  );
}
