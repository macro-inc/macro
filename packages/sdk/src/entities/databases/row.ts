import type { RowHistoryEntry } from '../../../generated/storage/types.gen';
import type { DatabaseTable } from './table';

/**
 * One row of a {@link DatabaseTable}.
 *
 * A row is not an entity of its own — it is owned and shared as part of its
 * database. Its cells are written with ops; see {@link Database.applyOps}.
 */
export class DatabaseRow {
  private constructor(
    /** The table this row belongs to. */
    readonly table: DatabaseTable,
    /** Identifier of the row. */
    readonly id: string,
  ) {}

  /** A handle to a row by id, within a table. */
  static byId(table: DatabaseTable, id: string): DatabaseRow {
    return new DatabaseRow(table, id);
  }

  /**
   * Every committed change that touched the row, newest first: who made it,
   * when, how, and the values of the columns it touched before and after.
   * A removed row's history still reads.
   *
   * @readonly
   */
  history(): Promise<RowHistoryEntry[]> {
    return this.table.database.rowHistory(this);
  }

  /**
   * This row's URL in the Macro web app: the database opened on this table,
   * revealing this row (highlighting it in table view or opening its record
   * panel). Hand it to users as the link to a row you created or changed.
   *
   * @readonly
   */
  webUrl(): string {
    const url = new URL(this.table.webUrl());
    url.searchParams.set('rowId', this.id);
    return url.toString();
  }

  /** Identity and {@link webUrl}, so serialized handles carry their link. */
  toJSON(): { id: string; tableId: string; url: string } {
    return { id: this.id, tableId: this.table.id, url: this.webUrl() };
  }
}
