import type {
  TableDetail,
  TableVersion,
} from '../../../generated/storage/types.gen';
import { MacroNotFoundError } from '../../utils';
import { DatabaseColumn } from './column';
import type { AddColumnOptions, Database } from './database';
import { DatabaseRow } from './row';
import type { SavedQuery, SaveQueryOptions } from './saved-query';
import { DatabaseView } from './view';
import type { DatabaseWebhook } from './webhook';

/**
 * One table (tab) of a {@link Database}.
 *
 * A table is not an entity of its own — it is owned and shared as part of its
 * database, and has no endpoint to read it directly. The handle resolves
 * through {@link Database.schema}, so reads after a write see the new state.
 */
export class DatabaseTable {
  private constructor(
    /** The database this table belongs to. */
    readonly database: Database,
    /** Identifier of the table. */
    readonly id: string,
  ) {}

  /** A handle to a table by id, within a database. Details load on first access. */
  static byId(database: Database, id: string): DatabaseTable {
    return new DatabaseTable(database, id);
  }

  /**
   * The table's record as the API returns it: the table, its columns, and
   * its views.
   *
   * @readonly
   */
  async detail(): Promise<TableDetail> {
    const { tables } = await this.database.schema();
    const found = tables.find((table) => table.table.id === this.id);
    if (!found) {
      throw new MacroNotFoundError(
        `table ${this.id} is not in database ${this.database.id}`,
      );
    }
    return found;
  }

  /**
   * The table's display name.
   *
   * @readonly
   */
  async name(): Promise<string> {
    return (await this.detail()).table.name;
  }

  /**
   * Rename only if the last-read display name is still current.
   *
   * @write
   * @idempotent
   */
  async rename(name: string): Promise<DatabaseTable> {
    await this.database.renameTable(this, name);
    return this;
  }

  /**
   * The table's current version, bumped by every committed change to its
   * schema or rows. Schema edits such as {@link reorderColumns} send it as
   * the base version they were made against, so a table that moved since
   * refuses the edit with a 409.
   *
   * @readonly
   */
  async version(): Promise<TableVersion> {
    return (await this.detail()).table.version;
  }

  /**
   * The table's fractional index within the database's tab order.
   *
   * @readonly
   */
  async position(): Promise<string> {
    return (await this.detail()).table.position;
  }

  /**
   * The table's columns, in display order.
   *
   * @readonly
   */
  async columns(): Promise<DatabaseColumn[]> {
    const { columns } = await this.detail();
    return columns.map((column) => DatabaseColumn.byId(this, column.column.id));
  }

  /**
   * Add a column to this table. Add several one at a time or in one
   * {@link Database.applyOps} batch: several at once with `Promise.all`
   * conflict (409). See {@link Database.addColumn}.
   *
   * @write
   */
  addColumn(options: AddColumnOptions): Promise<DatabaseColumn> {
    return this.database.addColumn(this, options);
  }

  /**
   * Persist a new column order. See {@link Database.reorderColumns}.
   *
   * @write
   * @idempotent
   */
  async reorderColumns(columns: DatabaseColumn[]): Promise<DatabaseTable> {
    await this.database.reorderColumns(this, columns);
    return this;
  }

  /**
   * A handle to one of the table's rows, by the id an insert answered.
   *
   * @readonly
   */
  row(id: string): DatabaseRow {
    return DatabaseRow.byId(this, id);
  }

  /**
   * The table's views, in their order.
   *
   * @readonly
   */
  async views(): Promise<DatabaseView[]> {
    const { views } = await this.detail();
    return views.map((view) => DatabaseView.byId(this, view.id));
  }

  /**
   * Create a webhook that inserts rows here. See {@link Database.createWebhook}.
   *
   * @write
   */
  createWebhook(): Promise<{ webhook: DatabaseWebhook; token: string }> {
    return this.database.createWebhook(this);
  }

  /**
   * Save a `SELECT` about this table as a live question. See {@link Database.saveQuery}.
   *
   * @write
   */
  saveQuery(options: SaveQueryOptions): Promise<SavedQuery> {
    return this.database.saveQuery({ ...options, table: this });
  }

  /**
   * Delete this table. See {@link Database.deleteTable}.
   *
   * @destructive
   * @idempotent
   */
  async delete(): Promise<void> {
    await this.database.deleteTable(this);
  }

  /**
   * This table's URL in the Macro web app: the database, opened on this
   * table. Hand it to users as the link to a table you built or changed.
   *
   * @readonly
   */
  webUrl(): string {
    const url = new URL(this.database.webUrl());
    url.searchParams.set('tableId', this.id);
    return url.toString();
  }

  /** Identity and {@link webUrl}, so serialized handles carry their link. */
  toJSON(): { id: string; databaseId: string; url: string } {
    return { id: this.id, databaseId: this.database.id, url: this.webUrl() };
  }
}
