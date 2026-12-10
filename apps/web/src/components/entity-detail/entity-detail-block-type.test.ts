import { describe, expect, it } from 'vitest';
import {
  entityDetailHostsSplitHeader,
  entityDetailOpensMarkdown,
} from './entity-detail-block-type';
import type { EntityDetailTarget } from './entity-detail-target';

const document = (
  fileType: string | undefined,
  subType?: 'task' | 'snippet' | 'skill'
): EntityDetailTarget => ({
  type: 'document',
  id: 'document-1',
  fileType,
  ...(subType ? { subType: { type: subType } } : {}),
});

describe('the viewer a document opens in', () => {
  it.each([
    { name: 'a PDF', fileType: 'pdf' },
    { name: 'a JPG image', fileType: 'jpg' },
    { name: 'a PNG image', fileType: 'png' },
    { name: 'an image named by its block', fileType: 'image' },
    { name: 'a video', fileType: 'mp4' },
    { name: 'a code file', fileType: 'py' },
    { name: 'a CSV', fileType: 'csv' },
    { name: 'a file stored without a type', fileType: undefined },
  ])('opens $name in its file viewer with its own header', ({ fileType }) => {
    const target = document(fileType);
    expect(entityDetailOpensMarkdown(target)).toBe(false);
    expect(entityDetailHostsSplitHeader(target)).toBe(true);
  });

  it('never opens a Word file in the Markdown viewer', () => {
    expect(entityDetailOpensMarkdown(document('docx'))).toBe(false);
  });

  it.each([
    { name: 'a note', fileType: 'md', subType: undefined },
    { name: 'a task', fileType: 'md', subType: 'task' as const },
    { name: 'a snippet', fileType: 'md', subType: 'snippet' as const },
    { name: 'a skill', fileType: 'md', subType: 'skill' as const },
  ])('opens $name in the Markdown viewer', ({ fileType, subType }) => {
    expect(entityDetailOpensMarkdown(document(fileType, subType))).toBe(true);
  });
});
