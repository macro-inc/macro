export type FolderUpload = { file: File; isFolder: boolean };

export type FolderDraft = {
  name: string;
  tags: Record<string, string[]>;
  files: FolderUpload[];
  createdId?: string;
  error?: string;
};

/** Owned by the host after it dismisses the submitted composer. */
export type FolderSubmission = { result: Promise<FolderOutcome> };

export type FolderOutcome =
  | { type: 'created'; id: string; name: string }
  | { type: 'failed'; draft: FolderDraft };
