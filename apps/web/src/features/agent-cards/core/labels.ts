import type { NamedSubType } from '@entity';
import type { CardItemType } from './types';

const DOCUMENT_KINDS: Record<string, string> = {
  md: 'Document',
  txt: 'Document',
  spreadsheet: 'Spreadsheet',
  csv: 'Spreadsheet',
  xlsx: 'Spreadsheet',
  pdf: 'PDF',
  docx: 'Word document',
  doc: 'Word document',
  pptx: 'Presentation',
  canvas: 'Canvas',
  psd: 'Photoshop file',
  fig: 'Figma file',
  png: 'Image',
  jpg: 'Image',
  jpeg: 'Image',
  gif: 'Image',
  webp: 'Image',
  svg: 'Image',
  mp4: 'Video',
  mov: 'Video',
  webm: 'Video',
};

/** What kind of document a file type is, as a reader would name it. */
export function documentKind(fileType: string | null | undefined): string {
  return (fileType && DOCUMENT_KINDS[fileType.toLowerCase()]) || 'Document';
}

// The app calls a `project` a folder and an `initiative` a project.
const ITEM_KINDS: Record<Exclude<CardItemType, 'document'>, string> = {
  database: 'Database',
  email_thread: 'Email',
  calendar_event: 'Event',
  project: 'Folder',
  channel: 'Channel',
  routine: 'Routine',
  form: 'Form',
  initiative: 'Project',
};

// A document with a subtype is that thing, whatever its file type.
const SUB_TYPE_KINDS: Record<NamedSubType, string> = {
  task: 'Task',
  snippet: 'Snippet',
  skill: 'Skill',
};

/** What is known of an item beyond its type, from the agent or the item. */
export type ItemKindDetail = {
  /** A document's file type: `md`, `pdf`, `canvas`. */
  fileType?: string | null;
  /** A document's subtype: a task, snippet or skill. */
  subType?: NamedSubType | null;
  /** A channel's type: a DM reads as one. */
  channelType?: string | null;
};

/** What kind of item a card shows, as a reader would name it. */
export function itemKind(
  type: CardItemType,
  detail: ItemKindDetail = {}
): string {
  if (type === 'document') {
    return detail.subType
      ? SUB_TYPE_KINDS[detail.subType]
      : documentKind(detail.fileType);
  }
  if (type === 'channel' && isDirectMessage(detail.channelType)) {
    return 'Direct message';
  }
  return ITEM_KINDS[type];
}

function isDirectMessage(channelType: string | null | undefined): boolean {
  return channelType === 'directMessage' || channelType === 'direct_message';
}
