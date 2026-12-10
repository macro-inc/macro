// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  crmWorkspaceMobileCreate,
  genericPipelineAddEntryMode,
} from './mobile-create';

describe('crmWorkspaceMobileCreate', () => {
  it('shows Contact on People and contact pipelines', () => {
    expect(
      crmWorkspaceMobileCreate({
        accessState: 'allowed',
        peopleActive: true,
        activityTab: undefined,
        pipelineId: undefined,
        pipelineRecordType: undefined,
        selecting: false,
      })
    ).toBe('contact');

    expect(
      crmWorkspaceMobileCreate({
        accessState: 'allowed',
        peopleActive: false,
        activityTab: undefined,
        pipelineId: 'p-contacts',
        pipelineRecordType: 'contact',
        selecting: false,
      })
    ).toBe('contact');
  });

  it('shows Company on Companies, lists, and company pipelines', () => {
    expect(
      crmWorkspaceMobileCreate({
        accessState: 'allowed',
        peopleActive: false,
        activityTab: undefined,
        pipelineId: undefined,
        pipelineRecordType: undefined,
        selecting: false,
      })
    ).toBe('company');

    expect(
      crmWorkspaceMobileCreate({
        accessState: 'allowed',
        peopleActive: false,
        activityTab: undefined,
        pipelineId: 'p-companies',
        pipelineRecordType: 'company',
        selecting: false,
      })
    ).toBe('company');
  });

  it('suppresses the workspace fallback on generic pipelines, loading pipelines, and Sales activity tabs', () => {
    expect(
      crmWorkspaceMobileCreate({
        accessState: 'allowed',
        peopleActive: false,
        activityTab: undefined,
        pipelineId: 'p-generic',
        pipelineRecordType: null,
        selecting: false,
      })
    ).toBe('suppress');

    expect(
      crmWorkspaceMobileCreate({
        accessState: 'allowed',
        peopleActive: false,
        activityTab: undefined,
        pipelineId: 'p-loading',
        pipelineRecordType: undefined,
        selecting: false,
      })
    ).toBe('suppress');

    for (const tab of ['tasks', 'email', 'notes', 'calls'] as const) {
      expect(
        crmWorkspaceMobileCreate({
          accessState: 'allowed',
          peopleActive: false,
          activityTab: tab,
          pipelineId: undefined,
          pipelineRecordType: undefined,
          selecting: false,
        })
      ).toBe('suppress');
    }
  });

  it('suppresses the optimistic app-wide Company fallback while CRM access is pending or errored', () => {
    for (const accessState of ['pending', 'error'] as const) {
      expect(
        crmWorkspaceMobileCreate({
          accessState,
          peopleActive: true,
          activityTab: undefined,
          pipelineId: undefined,
          pipelineRecordType: undefined,
          selecting: false,
        })
      ).toBe('suppress');

      expect(
        crmWorkspaceMobileCreate({
          accessState,
          peopleActive: false,
          activityTab: 'email',
          pipelineId: undefined,
          pipelineRecordType: undefined,
          selecting: false,
        })
      ).toBe('suppress');

      expect(
        crmWorkspaceMobileCreate({
          accessState,
          peopleActive: false,
          activityTab: undefined,
          pipelineId: 'p-companies',
          pipelineRecordType: 'company',
          selecting: false,
        })
      ).toBe('suppress');
    }
  });

  it('steps aside while the list has a selection, so the selection toolbar stays uncovered', () => {
    for (const peopleActive of [false, true]) {
      expect(
        crmWorkspaceMobileCreate({
          accessState: 'allowed',
          peopleActive,
          activityTab: undefined,
          pipelineId: undefined,
          pipelineRecordType: undefined,
          selecting: true,
        })
      ).toBe('suppress');
    }
  });

  it('does not override the app-wide slot when CRM access is denied', () => {
    expect(
      crmWorkspaceMobileCreate({
        accessState: 'denied',
        peopleActive: true,
        activityTab: undefined,
        pipelineId: undefined,
        pipelineRecordType: undefined,
        selecting: false,
      })
    ).toBe('none');

    expect(
      crmWorkspaceMobileCreate({
        accessState: 'denied',
        peopleActive: false,
        activityTab: undefined,
        pipelineId: 'p-shared',
        pipelineRecordType: 'contact',
        selecting: false,
      })
    ).toBe('none');
  });
});

describe('genericPipelineAddEntryMode', () => {
  it('uses the toolbar on desktop when editable and renders nothing when read-only', () => {
    for (const accessState of [
      'allowed',
      'pending',
      'error',
      'denied',
    ] as const) {
      expect(
        genericPipelineAddEntryMode({
          touch: false,
          accessState,
          canEdit: true,
        })
      ).toBe('toolbar');
      expect(
        genericPipelineAddEntryMode({
          touch: false,
          accessState,
          canEdit: false,
        })
      ).toBe('none');
    }
  });

  it('uses the floating Entry pill on touch with allowed CRM access, and suppresses when read-only', () => {
    expect(
      genericPipelineAddEntryMode({
        touch: true,
        accessState: 'allowed',
        canEdit: true,
      })
    ).toBe('floating');
    expect(
      genericPipelineAddEntryMode({
        touch: true,
        accessState: 'allowed',
        canEdit: false,
      })
    ).toBe('suppress');
  });

  it('suppresses the floating pill on touch while CRM access is pending or errored', () => {
    for (const accessState of ['pending', 'error'] as const) {
      expect(
        genericPipelineAddEntryMode({
          touch: true,
          accessState,
          canEdit: true,
        })
      ).toBe('suppress');
      expect(
        genericPipelineAddEntryMode({
          touch: true,
          accessState,
          canEdit: false,
        })
      ).toBe('suppress');
    }
  });

  it('leaves the app-wide floating slot alone for denied members on touch and keeps editable toolbar action', () => {
    expect(
      genericPipelineAddEntryMode({
        touch: true,
        accessState: 'denied',
        canEdit: true,
      })
    ).toBe('toolbar');
    expect(
      genericPipelineAddEntryMode({
        touch: true,
        accessState: 'denied',
        canEdit: false,
      })
    ).toBe('none');
  });
});
