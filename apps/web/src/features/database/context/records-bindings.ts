import type { JSX } from 'solid-js';
import type { BoardPositions } from '../../database-shared/board-positions';
import type {
  DatabaseMentionPickerProps,
  DatabaseTextEditorProps,
} from '../../database-shared/cell-editors';
import type {
  DatabaseCellFocus,
  DatabaseCellPresence,
} from '../core/cell-presence';
import type { DatabaseEntityType } from '../core/column-inference';
import type {
  DatabaseColumnCastsSource,
  DatabaseColumnConversion,
  DatabaseRelationTargets,
  DatabaseSchemaChange,
} from '../core/column-schema';
import type {
  DatabaseCellValue,
  DatabaseViewColumn,
} from '../core/database-view';
import type { GridCellEditorOptions } from '../core/grid-cell-editor';

export type RelationColumn = DatabaseViewColumn & {
  relation: NonNullable<DatabaseViewColumn['relation']>;
};

/** A relationship cell: the column always names the table its rows live in. */
type RelationCellProps = GridCellEditorOptions & {
  column: RelationColumn;
  value: DatabaseCellValue;
  canEdit: boolean;
  onWrite: (value: DatabaseCellValue) => Promise<boolean>;
};

/**
 * What a host gives a records editor beyond the database itself: how cells
 * show and open mentions and relations, column casts, board positions and
 * the other viewers' cells. Both editors take the same bindings.
 */
export type DatabaseRecordsBindings = {
  /** A board's card places. */
  boardPositions?: BoardPositions;
  renderTextEditor?: (props: DatabaseTextEditorProps) => JSX.Element;
  renderTextValue?: (value: string) => JSX.Element;
  /** Shows a URL cell's value as a link that opens it. */
  renderLinkValue?: (url: string) => JSX.Element;
  renderMentionPicker?: (props: DatabaseMentionPickerProps) => JSX.Element;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
  /** Opens document/file references in any column, including record panel fields. */
  onOpenDocumentMention?: (id: string) => void;
  /** Opens a Projects cell's project. */
  onOpenProjectMention?: (id: string) => void;
  /** Opens a database row cell's row directly in its database. */
  onOpenDatabaseRowMention?: (id: string) => void;
  /** Copies a direct link to a saved record; omitted on hosts without row URLs. */
  onCopyRecordLink?: (rowId: string) => void;
  /** Opens sharing for the parent database from the record panel, when permitted. */
  onShareRecord?: () => void;
  /** A Projects cell was written: projects open elsewhere read their rows again. */
  onProjectReferencesChanged?: () => void;
  renderRelationCell?: (props: RelationCellProps) => JSX.Element;
  relationTables?: DatabaseRelationTargets;
  columnCasts?: DatabaseColumnCastsSource;
  onConvertColumn?: (
    columnId: string,
    conversion: DatabaseColumnConversion
  ) => DatabaseSchemaChange<string>;
  onCellFocus?: (cell: DatabaseCellFocus | undefined) => void;
  remoteUsers?: DatabaseCellPresence[];
};
