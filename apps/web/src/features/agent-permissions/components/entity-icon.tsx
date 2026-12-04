import BuildingsIcon from '@icon/system/regular/buildings.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import ChatsIcon from '@icon/system/regular/chats.svg';
import CheckSquareIcon from '@icon/system/regular/check-square.svg';
import ClipboardIcon from '@icon/system/regular/clipboard-text.svg';
import ClockIcon from '@icon/system/regular/clock-clockwise.svg';
import DatabaseIcon from '@icon/system/regular/database.svg';
import EnvelopeIcon from '@icon/system/regular/envelope-simple.svg';
import FileTextIcon from '@icon/system/regular/file-text.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import TableIcon from '@icon/system/regular/table.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import VideoIcon from '@icon/system/regular/video-camera.svg';
import { type Component, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';

// SDK entity folders with an obvious glyph; the rest show none (design 10
// shows rows without one too), keeping the label aligned.
const ENTITY_ICONS: Record<string, Component<{ class?: string }>> = {
  documents: FileTextIcon,
  projects: FolderIcon,
  tasks: CheckSquareIcon,
  email: EnvelopeIcon,
  calendar: CalendarIcon,
  channels: ChatIcon,
  messages: ChatIcon,
  chats: ChatsIcon,
  'external-chat': ChatsIcon,
  crm: BuildingsIcon,
  calls: PhoneIcon,
  meetings: VideoIcon,
  databases: DatabaseIcon,
  spreadsheets: TableIcon,
  forms: ClipboardIcon,
  routines: ClockIcon,
  users: UsersIcon,
  teams: UsersIcon,
};

/** The glyph of an SDK entity, or an empty 16px slot. */
export function EntityIcon(props: { entity: string }) {
  return (
    <span class="flex size-4 shrink-0 items-center justify-center text-ink-muted">
      <Show when={ENTITY_ICONS[props.entity]}>
        {(icon) => <Dynamic component={icon()} class="size-4" />}
      </Show>
    </span>
  );
}
