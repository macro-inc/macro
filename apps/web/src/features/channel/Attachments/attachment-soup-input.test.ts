import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import type { ApiChannelAttachment } from '@service-storage/generated/schemas/apiChannelAttachment';
import { describe, expect, it } from 'vitest';
import { attachmentSoupInput } from './attachment-soup-input';

const TYPES = [
  'document',
  'email',
  'chat',
  'channel',
  'project',
  'call',
  'initiative',
  'md',
];

/** The attachments the recorded first pages were sent for: every type in turn. */
function attachments(count: number): ApiChannelAttachment[] {
  return Array.from(
    { length: count },
    (_, index) =>
      ({
        entity_id: `00000000-0000-4000-800a-${String(index).padStart(12, '0')}`,
        entity_type: TYPES[index % TYPES.length],
      }) as ApiChannelAttachment
  );
}

describe('attachmentSoupInput', () => {
  it('sends the first page and input key it sent before', () => {
    for (const count of [8, 16])
      expect(firstPageRecord(attachmentSoupInput(attachments(count)))).toEqual(
        recordedFirstPage(`channels.attachments.${count}`)
      );
    expect(firstPageRecord(attachmentSoupInput(attachments(1)))).toEqual(
      recordedFirstPage('channels.attachments.document-only')
    );
  });
});
