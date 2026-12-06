import type { EntityData, ProjectEntity } from '@entity';
import { match } from 'ts-pattern';
import { isOptimisticFolderId } from './drive-optimistic-folders';
import type { DriveShareScope } from './drive-share-provenance';
import type {
  DriveUndoResult,
  UndoableEntityRef,
  UndoableEntityType,
} from './drive-undo';
import type { DriveLocation } from './types';

/** The items Drive's undo history can hold. */
export function toUndoableType(
  type: EntityData['type']
): UndoableEntityType | undefined {
  return match(type)
    .with('document', 'project', 'chat', 'email', 'database', 'form', (t) => t)
    .otherwise(() => undefined);
}

/** Trash holds these; everything else is deleted outright. */
export function isTrashableType(type: EntityData['type']): boolean {
  return match(type)
    .with('document', 'project', 'chat', 'database', 'form', () => true)
    .otherwise(() => false);
}

export function toUndoableRef(
  entity: Pick<EntityData, 'id' | 'type' | 'name'>
): UndoableEntityRef | undefined {
  const type = toUndoableType(entity.type);
  return type ? { id: entity.id, type, name: entity.name } : undefined;
}

/** Whether the viewer may rename, move, or trash the item. */
export function canMutateDriveEntity(
  entity: EntityData,
  viewerId: string | undefined
): boolean {
  if (!viewerId) return false;
  if (entity.type === 'project' && isOptimisticFolderId(entity.id)) {
    return false;
  }
  if (entity.type === 'database') return entity.grant === 'owner';
  return entity.ownerId === viewerId;
}

/** What a Drive write tells the viewer; the live notifier words it. */
export type DriveNotice =
  | { kind: 'moved'; count: number; destination: string }
  | { kind: 'moved_to_root'; count: number }
  | { kind: 'renamed' }
  | { kind: 'trashed'; count: number }
  | { kind: 'filed_into_folder'; destination: string }
  | { kind: 'move_failed' }
  | { kind: 'trash_failed' }
  | { kind: 'folder_create_failed' }
  | { kind: 'favorites_update_failed' }
  | { kind: 'undo_skipped' }
  | { kind: 'undo_failed' }
  | { kind: 'move_undone'; count: number }
  | { kind: 'restored'; count: number }
  | { kind: 'rename_undone' };

/** What an undo tells the viewer; nothing when there was nothing to undo. */
export function undoNotice(result: DriveUndoResult): DriveNotice | undefined {
  return match(result)
    .with({ status: 'empty' }, { status: 'busy' }, () => undefined)
    .with({ status: 'skipped' }, (): DriveNotice => ({ kind: 'undo_skipped' }))
    .with({ status: 'failed' }, (): DriveNotice => ({ kind: 'undo_failed' }))
    .with({ status: 'undone' }, ({ action }) =>
      match(action)
        .with(
          { kind: 'move' },
          ({ items }): DriveNotice => ({
            kind: 'move_undone',
            count: items.length,
          })
        )
        .with(
          { kind: 'trash' },
          ({ items }): DriveNotice => ({
            kind: 'restored',
            count: items.length,
          })
        )
        .with(
          { kind: 'rename' },
          (): DriveNotice => ({ kind: 'rename_undone' })
        )
        .exhaustive()
    )
    .exhaustive();
}

export type DriveAskAiContext = {
  selected?: readonly EntityData[];
  folder?: ProjectEntity;
  location?: DriveLocation;
  shareScope?: DriveShareScope;
  searchQuery?: string;
};

const FOLDER_INSTRUCTIONS =
  'The user opened this agent session from a folder in Macro Drive. Focus on finding, summarizing, answering questions about, or organizing items inside this folder.';
const DRIVE_INSTRUCTIONS =
  'The user opened this agent session from Macro Drive. Help them discuss, search, summarize, or organize the files and folders in the area they were viewing.';

/**
 * The agent session Ask AI opens. Its instructions carry only fixed text and
 * opaque ids; item names and the search text, which people who share with
 * the viewer can write, reach the agent in the user's own message.
 */
function askAiDriveContext(context: DriveAskAiContext | undefined) {
  const selected = context?.selected ?? [];
  const location = context?.location;
  const scope = context?.shareScope;
  const sharedTab = location?.kind === 'tab' && location.tab === 'shared';
  return {
    tab: location?.kind === 'tab' ? location.tab : undefined,
    shareScope: sharedTab && scope && scope !== 'all' ? scope : undefined,
    folderId: context?.folder?.id,
    selected: selected
      .slice(0, 10)
      .map((item) => ({ id: item.id, type: item.type })),
    moreSelected: Math.max(0, selected.length - 10),
  };
}

export function driveAskAiPrompt(
  context: DriveAskAiContext | undefined,
  mention: (entity: EntityData) => string | undefined
): { input: string; instructions: string } {
  const selected = context?.selected ?? [];
  const folder = context?.folder;
  const query = context?.searchQuery?.trim();
  const instructions = [
    folder ? FOLDER_INSTRUCTIONS : DRIVE_INSTRUCTIONS,
    `Drive context: ${JSON.stringify(askAiDriveContext(context))}`,
  ].join('\n\n');

  // Seed the composer with @mentions of the selection, or else the open
  // folder, so the user can type a question straight away.
  const mentioned = selected.length > 0 ? selected.slice(0, 5) : [];
  if (mentioned.length === 0 && folder) mentioned.push(folder);
  const parts = mentioned.flatMap((entity) => {
    const token = mention(entity);
    return token ? [token] : [];
  });
  if (query) parts.push(query);
  return {
    input: parts.length > 0 ? `${parts.join(' ')} ` : '',
    instructions,
  };
}
