import type {
  ContractDatabaseColor,
  ContractDatabase as ContractDatabaseRecord,
} from '../../../generated/storage/types.gen';

/**
 * A Contracts database: a named collection of signing packets, such as
 * "NDAs". Every packet lives in at least one. Not a Macro database
 * (`macro.databases`): it holds no tables or rows.
 */
export class ContractDatabase {
  /** Its name, when read from `contracts.databases()` or a create. */
  readonly name?: string;

  /** The accent the app shows beside its name, when read with the name. */
  readonly color?: ContractDatabaseColor;

  private constructor(
    /** Correlation identity of the database. */
    readonly id: string,
    record?: ContractDatabaseRecord,
  ) {
    this.name = record?.name;
    this.color = record?.color;
  }

  /**
   * Reference a Contracts database by id. Its name and color come from
   * `contracts.databases()` or `contracts.createDatabase()`.
   */
  static byId(id: string): ContractDatabase {
    return new ContractDatabase(id);
  }

  /** @internal A database the API returned. */
  static from(record: ContractDatabaseRecord): ContractDatabase {
    return new ContractDatabase(record.id, record);
  }

  /** Serialize the database reference. */
  toJSON() {
    return { id: this.id, name: this.name, color: this.color };
  }
}
