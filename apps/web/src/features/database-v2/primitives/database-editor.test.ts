import { describe, expect, it } from 'vitest';
import { databaseEditorFor } from './database-editor';

describe('databaseEditorFor', () => {
  it('waits while the flag loads, even when it reads as off', () => {
    expect(databaseEditorFor({ loading: true, enabled: false })).toBe(
      'loading'
    );
  });

  it('picks the editor from the answered flag', () => {
    expect(databaseEditorFor({ loading: false, enabled: true })).toBe('v2');
    expect(databaseEditorFor({ loading: false, enabled: false })).toBe('old');
  });
});
