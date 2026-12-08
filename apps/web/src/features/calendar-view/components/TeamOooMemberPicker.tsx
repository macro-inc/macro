import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { sheetActionClasses } from '@components/app/mobile/SheetFooter';
import { idToDisplayName, idToEmail } from '@core/user';
import { Popover } from '@kobalte/core/popover';
import { PropertyEntitySelector } from '@property/editors/selectors/PropertyEntitySelector';
import { Button, cn, MenuLayer } from '@ui';
import {
  type Accessor,
  type ComponentProps,
  createMemo,
  createSignal,
} from 'solid-js';

/** Whose time off the Team out of office section shows, and how to change it. */
export interface TeamOooMemberChoice {
  members: Accessor<readonly { user_id: string }[]>;
  selectedMemberIds: Accessor<ReadonlySet<string>>;
  defaultMemberIds: Accessor<ReadonlySet<string>>;
  setMembers: (ownerIds: readonly string[]) => void;
  resetMembers: () => void;
}

/** The calendar's own choice, which the desktop and phone sidebars change. */
export function useTeamOooMemberChoice(): TeamOooMemberChoice {
  const calendarView = useCalendarView();
  return {
    members: calendarView.teamOooMembers,
    selectedMemberIds: calendarView.teamOooMemberIds,
    defaultMemberIds: calendarView.teamOooDefaultMemberIds,
    setMembers: calendarView.setTeamOooMembers,
    resetMembers: calendarView.resetTeamOooMembers,
  };
}

const sameIds = (left: ReadonlySet<string>, right: ReadonlySet<string>) =>
  left.size === right.size && [...left].every((id) => right.has(id));

/**
 * The teammate search, with Select all and Reset above it as in the inbox
 * filter, so the keyboard reaches them without walking every row.
 */
export function TeamOooMemberPicker(props: {
  choice: TeamOooMemberChoice;
  sheet?: boolean;
  /** Escape in the search. */
  onCancel: () => void;
}) {
  // The Assignees picker's names: an address without a name shows its local
  // part beside it, as a named person's row does.
  const users = createMemo(() =>
    props.choice.members().map((member) => ({
      id: member.user_id,
      email: idToEmail(member.user_id),
      name: idToDisplayName(member.user_id),
    }))
  );
  // Pressing an action keeps focus in the search, as picking a row does, so
  // the phone keyboard stays up.
  const keepSearchFocus = (event: Event) => event.preventDefault();
  const size = () => (props.sheet ? 'lg' : 'xs');

  return (
    <div class={cn(props.sheet && 'flex min-h-0 flex-1 flex-col')}>
      <div
        class={cn(
          'flex shrink-0 items-center justify-between gap-2 border-b border-edge-muted',
          props.sheet ? 'px-4 pb-2' : 'p-1.5'
        )}
        onPointerDown={keepSearchFocus}
        onMouseDown={keepSearchFocus}
      >
        <Button
          variant="ghost"
          size={size()}
          class={props.sheet ? sheetActionClasses() : undefined}
          onClick={() =>
            props.choice.setMembers(
              props.choice.members().map((member) => member.user_id)
            )
          }
        >
          {t('calendar.selectAll')}
        </Button>
        <Button
          variant="ghost"
          size={size()}
          class={props.sheet ? sheetActionClasses() : undefined}
          onClick={() => props.choice.resetMembers()}
        >
          {t('calendar.reset')}
        </Button>
      </div>
      <PropertyEntitySelector
        config={{
          specificEntityType: 'USER',
          isMultiSelect: true,
          get placeholder() {
            return t('calendar.searchTeammates');
          },
          get emptyMessage() {
            return t('calendar.noTeammatesFound');
          },
          users,
          visibleCheckboxes: true,
          fillHeight: props.sheet,
        }}
        presentation={props.sheet ? 'sheet' : undefined}
        autoFocus={props.sheet === true}
        selectedOptions={() => new Set(props.choice.selectedMemberIds())}
        setSelectedOptions={(ids) => props.choice.setMembers([...ids])}
        onCancel={props.onCancel}
      />
    </div>
  );
}

/**
 * The desktop popover's content. It opens on the search, as it did when the
 * search was its first control: the popover would focus Select all, and a
 * held Enter or a Space would press it before the search took focus.
 */
export function TeamOooMemberPopoverContent(props: {
  choice: TeamOooMemberChoice;
  onClose: () => void;
  onPointerDownOutside?: ComponentProps<
    typeof Popover.Content
  >['onPointerDownOutside'];
}) {
  let content: HTMLDivElement | undefined;
  return (
    <Popover.Portal>
      <MenuLayer>
        <Popover.Content
          ref={content}
          class="menu-surface z-action-menu w-80 max-w-[calc(100vw-2rem)]"
          onOpenAutoFocus={(event: Event) => {
            event.preventDefault();
            content
              ?.querySelector<HTMLInputElement>('input:not([type="checkbox"])')
              ?.focus();
          }}
          onPointerDownOutside={props.onPointerDownOutside}
        >
          <Popover.Title class="sr-only">
            {t('calendar.configureTeamCalendars')}
          </Popover.Title>
          <TeamOooMemberPicker choice={props.choice} onCancel={props.onClose} />
        </Popover.Content>
      </MenuLayer>
    </Popover.Portal>
  );
}

/**
 * The phone's picker sheet. Picks stay a draft until Done, as in the
 * Assignees sheet, so Cancel leaves the section as it was.
 */
export function TeamOooMemberSheet(props: {
  choice: TeamOooMemberChoice;
  open: boolean;
  onClose: () => void;
}) {
  return (
    <PickerSheet.Root open={props.open} onCancel={props.onClose}>
      <TeamOooMemberDraft choice={props.choice} onClose={props.onClose} />
    </PickerSheet.Root>
  );
}

/** Mounts with each opening, so every draft starts from what is shown. */
function TeamOooMemberDraft(props: {
  choice: TeamOooMemberChoice;
  onClose: () => void;
}) {
  const [draft, setDraft] = createSignal<ReadonlySet<string>>(
    new Set(props.choice.selectedMemberIds())
  );
  // Reset forgets the saved choice on Done, so the default keeps following
  // the team rather than freezing today's first teammates.
  const [reset, setReset] = createSignal(false);
  const choose = (ids: readonly string[]) => {
    setDraft(new Set(ids));
    setReset(false);
  };
  const draftChoice: TeamOooMemberChoice = {
    members: () => props.choice.members(),
    selectedMemberIds: draft,
    defaultMemberIds: () => props.choice.defaultMemberIds(),
    setMembers: choose,
    resetMembers: () => {
      setDraft(new Set(props.choice.defaultMemberIds()));
      setReset(true);
    },
  };
  const done = () => {
    if (reset()) props.choice.resetMembers();
    else if (!sameIds(draft(), props.choice.selectedMemberIds()))
      props.choice.setMembers([...draft()]);
    props.onClose();
  };
  return (
    <>
      <PickerSheet.Header
        title={t('calendar.configureTeamCalendars')}
        onDone={done}
      />
      <PickerSheet.Body>
        <TeamOooMemberPicker
          choice={draftChoice}
          sheet
          onCancel={props.onClose}
        />
      </PickerSheet.Body>
    </>
  );
}
