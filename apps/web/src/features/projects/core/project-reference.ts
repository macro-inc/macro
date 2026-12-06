/** The company or contact a deal is for. */
export type PipelineRecord = { type: 'company' | 'contact'; id: string };

/** A row that names a project in one of its cells: what the project lists as Referenced by. */
export type ProjectReference =
  | {
      kind: 'database_row';
      rowId: string;
      databaseId: string;
      tableId: string;
      /** The database's name. */
      containerName: string;
      /** The row's first column, when it holds text. */
      title?: string;
    }
  | {
      kind: 'pipeline_row';
      rowId: string;
      pipelineId: string;
      /** The pipeline's name. */
      containerName: string;
      /** The company or contact a deal is for; a generic pipeline has none. */
      record?: PipelineRecord;
      /** A generic pipeline row's primary column text. */
      title?: string;
    };
