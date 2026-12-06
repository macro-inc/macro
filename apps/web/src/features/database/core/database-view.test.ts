// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { resolveCellMentionOpener } from './database-view';

describe('resolveCellMentionOpener', () => {
  const openDocument = () => 'doc';
  const openProject = () => 'project';
  const openTitle = () => 'title';

  it('opts into Shift-opening for a title column using a host title opener', () => {
    expect(
      resolveCellMentionOpener({ specificEntityType: 'COMPANY' }, true, {
        project: openProject,
        title: openTitle,
      })
    ).toEqual({ open: openTitle, shiftOpens: true });

    expect(
      resolveCellMentionOpener({ specificEntityType: 'CONTACT' }, true, {
        title: openTitle,
      })
    ).toEqual({ open: openTitle, shiftOpens: true });
  });

  it('does not depend on getter reference stability across reactive reads', () => {
    const props = {
      get onOpenTitleMention() {
        return () => 'fresh';
      },
    };
    const result = resolveCellMentionOpener(
      { specificEntityType: 'COMPANY' },
      true,
      { title: props.onOpenTitleMention }
    );
    expect(result.shiftOpens).toBe(true);
    expect(result.open?.()).toBe('fresh');
  });

  it('keeps Shift-opening off for document and project columns even on the title column', () => {
    expect(
      resolveCellMentionOpener({ specificEntityType: 'DOCUMENT' }, true, {
        document: openDocument,
        title: openTitle,
      })
    ).toEqual({ open: openDocument, shiftOpens: false });

    expect(
      resolveCellMentionOpener({ specificEntityType: 'INITIATIVE' }, true, {
        project: openProject,
        title: openTitle,
      })
    ).toEqual({ open: openProject, shiftOpens: false });
  });

  it('keeps Shift-opening off when no title opener is provided or on non-title columns', () => {
    expect(
      resolveCellMentionOpener({ specificEntityType: 'USER' }, true, {
        project: openProject,
      })
    ).toEqual({ open: undefined, shiftOpens: false });

    expect(
      resolveCellMentionOpener({ specificEntityType: 'COMPANY' }, false, {
        title: openTitle,
      })
    ).toEqual({ open: undefined, shiftOpens: false });
  });
});
