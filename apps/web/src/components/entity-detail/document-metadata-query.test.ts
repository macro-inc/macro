import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import { isLocallySortable } from '@queries/soup/graphql/reconciliation';
import { describe, expect, it } from 'vitest';
import {
  documentMetadataOptions,
  documentMetadataSoupInput,
} from './document-metadata-query';

describe('documentMetadataSoupInput', () => {
  it('asks for a sort the local cache can answer', () => {
    const input = documentMetadataSoupInput('doc-1');
    expect(input.sortMethod).toBeDefined();
    expect(isLocallySortable(input.sortMethod)).toBe(true);
  });

  it('sends the first page and input key the hover card sent before', () => {
    expect(
      firstPageRecord(
        documentMetadataSoupInput(recordedIds('12', 1)[0]),
        'preview'
      )
    ).toEqual(recordedFirstPage('document-metadata'));
  });
});

describe('documentMetadataOptions', () => {
  it('reads the document from the cache first, without notifications', () => {
    expect(documentMetadataOptions('doc-1')).toEqual({
      ignoresNotifications: true,
      staleTime: 60_000,
      graphqlCacheFirstEntities: [
        { entityType: 'DOCUMENT', entityId: 'doc-1' },
      ],
    });
  });
});
