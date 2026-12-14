/** The cell this client has focused, as shared with the table's other viewers. */
export type DatabaseCellFocus = {
  rowId: string;
  columnId?: string;
  endRowId?: string;
  endColumnId?: string;
  editing: boolean;
};

/** Another viewer of the same table; no row or column means no cell. */
export type DatabaseCellPresence = {
  peerId?: string;
  userId: string;
  rowId?: string;
  columnId?: string;
  endRowId?: string;
  endColumnId?: string;
  editing: boolean;
  /** False for a viewer whose access is view-only; absent from older servers. */
  canEdit?: boolean;
};
