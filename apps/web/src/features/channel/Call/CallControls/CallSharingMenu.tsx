import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import RecordingDot from '@icon/system/fill/circle-fill.svg';
import StopSquare from '@icon/system/fill/stop-fill.svg';
import CaretUp from '@icon/system/regular/caret-up.svg';
import Hash from '@icon/system/regular/hash.svg';
import Lock from '@icon/system/regular/lock-simple.svg';
import RecordingStopped from '@icon/system/regular/record.svg';
import Users from '@icon/system/regular/users-three.svg';
import { Button, type ButtonProps, cn, Dropdown, SingleSelectCheck } from '@ui';
import {
  type Accessor,
  type Component,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { CallSettingsMenu } from './CallSettingsMenu';

type SharingMode = 'team' | 'channel' | 'private';

type SharingOption = {
  value: 'team' | 'private';
  label: string;
  description: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
};

type SharingMenuProps = {
  sharedWithTeam: boolean;
  disabled: boolean;
  onToggle: () => void;
  onOpenChange: (open: boolean) => void;
  /** Present only when the discussion is authorized through this channel. */
  channelName?: string;
  /** A participant stopped the recording; the call cannot record again. */
  recordingStopped: boolean;
  /** Stops the recording for everyone. */
  onStopRecording: () => void;
};

function sharingMode(props: SharingMenuProps): SharingMode {
  if (props.sharedWithTeam) return 'team';
  return props.channelName ? 'channel' : 'private';
}

function MenuRowContent(props: {
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  label: string;
  description: string;
  descriptionId: string;
  /** Present on choices: draws the check column. */
  selected?: boolean;
  danger?: boolean;
}) {
  return (
    <>
      <Dynamic
        component={props.icon}
        class={cn(
          'mt-0.5 size-4 shrink-0 self-start',
          props.danger && 'text-failure'
        )}
      />
      <div class="min-w-0 flex-1">
        <span class={cn('block', props.danger && 'text-failure')}>
          {props.label}
        </span>
        <span id={props.descriptionId} class="block text-xs text-ink-muted">
          {props.description}
        </span>
      </div>
      <Show when={props.selected !== undefined}>
        <span class="mt-1 size-3 shrink-0 self-start" aria-hidden="true">
          <SingleSelectCheck active={!!props.selected} />
        </span>
      </Show>
    </>
  );
}

/** Stop recording, or the stopped state in its place. */
function RecordingRowContent(props: {
  stopped: boolean;
  descriptionId: string;
}) {
  return (
    <Show
      when={props.stopped}
      fallback={
        <MenuRowContent
          icon={StopSquare}
          label={t('calls.stopRecording')}
          description={t('calls.stopRecordingDescription')}
          descriptionId={props.descriptionId}
          danger
        />
      }
    >
      <MenuRowContent
        icon={RecordingStopped}
        label={t('calls.recordingStopped')}
        description={t('calls.recordingStoppedDescription')}
        descriptionId={props.descriptionId}
      />
    </Show>
  );
}

/** The After the call ends menu; each caller draws its own trigger. */
function SharingMenu(
  props: SharingMenuProps & {
    trigger: (
      triggerProps: ButtonProps,
      open: Accessor<boolean>
    ) => JSX.Element;
  }
) {
  const [open, setOpen] = createSignal(false);
  const id = createUniqueId();
  const selected = () => (props.sharedWithTeam ? 'team' : 'private');
  const options = (): SharingOption[] => [
    {
      value: 'team',
      label: t('calls.shareWithTeam'),
      description: t('calls.creatorTeamDescription'),
      icon: Users,
    },
    {
      value: 'private',
      label: props.channelName
        ? t('calls.shareWithChannel')
        : t('calls.keepPrivate'),
      description: props.channelName
        ? t('calls.channelOnlyDescription', { channel: props.channelName })
        : t('calls.privateDescription'),
      icon: props.channelName ? Hash : Lock,
    },
  ];
  const setMenuOpen = (open: boolean) => {
    setOpen(open);
    props.onOpenChange(open);
  };
  const select = (value: string) => {
    if (props.disabled) return;
    if (value !== selected()) props.onToggle();
    setMenuOpen(false);
  };
  const stopRecording = () => {
    if (props.disabled || props.recordingStopped) return;
    props.onStopRecording();
    setMenuOpen(false);
  };
  const recordingLabel = () =>
    props.recordingStopped
      ? t('calls.recordingStopped')
      : t('calls.stopRecording');

  return (
    <CallSettingsMenu
      title={t('calls.afterCallEnds')}
      open={open()}
      onOpenChange={setMenuOpen}
      trigger={(triggerProps) => props.trigger(triggerProps, open)}
      mobileContent={
        <>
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
                  disabled={props.disabled}
                  onClick={() => select(option.value)}
                >
                  <MenuRowContent
                    icon={option.icon}
                    label={option.label}
                    description={option.description}
                    descriptionId={`${id}-${option.value}`}
                    selected={selected() === option.value}
                  />
                </MobileDrawer.Item>
              )}
            </For>
          </MobileDrawer.Section>
          <MobileDrawer.Section>
            <MobileDrawer.Item
              aria-label={recordingLabel()}
              aria-describedby={`${id}-recording`}
              disabled={props.disabled || props.recordingStopped}
              onClick={stopRecording}
            >
              <RecordingRowContent
                stopped={props.recordingStopped}
                descriptionId={`${id}-recording`}
              />
            </MobileDrawer.Item>
          </MobileDrawer.Section>
        </>
      }
    >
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
                disabled={props.disabled}
              >
                <MenuRowContent
                  icon={option.icon}
                  label={option.label}
                  description={option.description}
                  descriptionId={`${id}-${option.value}`}
                  selected={selected() === option.value}
                />
              </Dropdown.RadioItem>
            )}
          </For>
        </Dropdown.RadioGroup>
      </Dropdown.Group>
      <Dropdown.Separator />
      <Dropdown.Group>
        <Dropdown.Item
          textValue={recordingLabel()}
          aria-label={recordingLabel()}
          aria-describedby={`${id}-recording`}
          disabled={props.disabled || props.recordingStopped}
          onSelect={stopRecording}
        >
          <RecordingRowContent
            stopped={props.recordingStopped}
            descriptionId={`${id}-recording`}
          />
        </Dropdown.Item>
      </Dropdown.Group>
    </CallSettingsMenu>
  );
}

/** Call sharing inside a control bar: the mode's icon, its short name and a caret. */
export function CallSharingMenu(
  props: SharingMenuProps & { compact?: boolean; size?: 'md' | 'lg' }
) {
  const label = () =>
    match(sharingMode(props))
      .with('team', () => t('calls.team'))
      .with('channel', () => t('calls.channel'))
      .with('private', () => t('calls.private'))
      .exhaustive();
  const sharingIcon = () =>
    match(sharingMode(props))
      .with('team', () => Users)
      .with('channel', () => Hash)
      .with('private', () => Lock)
      .exhaustive();

  return (
    <SharingMenu
      sharedWithTeam={props.sharedWithTeam}
      disabled={props.disabled}
      onToggle={props.onToggle}
      onOpenChange={props.onOpenChange}
      channelName={props.channelName}
      recordingStopped={props.recordingStopped}
      onStopRecording={props.onStopRecording}
      trigger={(triggerProps, open) => (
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
          <Dynamic component={sharingIcon()} class="size-4" />
          <Show when={!props.compact}>
            <span>{label()}</span>
            <CaretUp class="size-3" />
          </Show>
        </Button>
      )}
    />
  );
}

/**
 * The call's recording at the start of the desktop control bar: a steady red
 * dot and who gets the recording once the call ends. `iconOnly` leaves the
 * name to the tooltip and accessible name where the row has no room for it;
 * a compact bar keeps only the dot, as its other menus drop their carets.
 */
export function CallRecordingSharingMenu(
  props: SharingMenuProps & { compact?: boolean; iconOnly?: boolean }
) {
  const label = () =>
    match(sharingMode(props))
      .with('team', () => t('calls.shareWithTeam'))
      .with('channel', () => t('calls.shareWithChannel'))
      .with('private', () => t('calls.keepPrivate'))
      .exhaustive();
  const name = () =>
    props.recordingStopped
      ? t('calls.recordingStoppedSharingLabel', { mode: label() })
      : t('calls.recordingSharingLabel', { mode: label() });

  return (
    <SharingMenu
      sharedWithTeam={props.sharedWithTeam}
      disabled={props.disabled}
      onToggle={props.onToggle}
      onOpenChange={props.onOpenChange}
      channelName={props.channelName}
      recordingStopped={props.recordingStopped}
      onStopRecording={props.onStopRecording}
      trigger={(triggerProps, open) => (
        <Button
          {...triggerProps}
          size={props.compact ? 'icon-md' : 'lg'}
          variant="secondary"
          aria-label={name()}
          disabled={props.disabled}
          tooltip={{ content: name(), placement: 'top', disabled: open() }}
        >
          <Show
            when={props.recordingStopped}
            fallback={<RecordingDot class="size-3 text-failure" />}
          >
            <RecordingStopped class="size-3 text-ink-muted" />
          </Show>
          <Show when={!props.iconOnly}>
            <span>
              {props.recordingStopped ? t('calls.recordingStopped') : label()}
            </span>
          </Show>
          <Show when={!props.compact}>
            <CaretUp
              class="size-3 transition-transform duration-200 ease-out motion-reduce:transition-none"
              classList={{ 'rotate-180': open() }}
            />
          </Show>
        </Button>
      )}
    />
  );
}
