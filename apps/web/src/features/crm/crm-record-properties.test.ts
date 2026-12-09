import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  CRM_RECORD_PROPERTY_ORDER,
  createCrmRecordPanelRows,
} from './crm-record-properties';

describe('createCrmRecordPanelRows', () => {
  it('conceals Companies and Contacts rows and Add property entries until CRM access is proven, then shows non-metadata defaults while keeping Add property suppressed', () => {
    const [canUseCrm, setCanUseCrm] = createSignal(false);
    const rows = createCrmRecordPanelRows(canUseCrm);

    expect(rows.defaultProperties()).toEqual([]);
    expect(rows.hidePropertyDefinitionIds).toEqual([
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ]);
    expect(rows.addPropertyHiddenDefinitionIds()).toEqual([
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ]);
    expect(rows.pinnedPropertyDefinitionOrder).toEqual(
      CRM_RECORD_PROPERTY_ORDER
    );

    setCanUseCrm(true);

    const defaults = rows.defaultProperties();
    expect(defaults.map((property) => property.propertyDefinitionId)).toEqual([
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ]);
    expect(defaults.map((property) => property.specificEntityType)).toEqual([
      'COMPANY',
      'CONTACT',
    ]);
    // Email threads filter out `isMetadata === true` in EmailSidePanelSections;
    // both default rows must survive that filter.
    expect(defaults.every((property) => property.isMetadata !== true)).toBe(
      true
    );
    expect(rows.hidePropertyDefinitionIds).toEqual([]);
    // Unlike file panels (useCrmRecordHiddenRows), panels with default CRM rows
    // keep Companies and Contacts out of Add property when CRM is enabled too.
    expect(rows.addPropertyHiddenDefinitionIds()).toEqual([
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ]);

    setCanUseCrm(false);
    expect(rows.defaultProperties()).toEqual([]);
    expect(rows.hidePropertyDefinitionIds).toEqual([
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ]);
  });
});
