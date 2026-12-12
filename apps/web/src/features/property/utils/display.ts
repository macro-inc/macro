import { t } from '@app/lib/i18n';

/**
 * Get dropdown options for property data types
 * This is the single source of truth for all property type labels
 */
export const getPropertyDataTypeDropdownOptions = () => [
  {
    value: 'string' as const,
    get label() {
      return t('taskProperties.typeInput');
    },
  },
  {
    value: 'number' as const,
    get label() {
      return t('taskProperties.typeInputNumber');
    },
  },
  {
    value: 'boolean' as const,
    get label() {
      return t('taskProperties.typeCheckbox');
    },
  },
  {
    value: 'date' as const,
    get label() {
      return t('taskProperties.typeDate');
    },
  },
  {
    value: 'date_range' as const,
    get label() {
      return t('taskProperties.typeTimeRange');
    },
  },
  {
    value: 'link' as const,
    get label() {
      return t('taskProperties.typeLink');
    },
  },
  {
    value: 'select_string' as const,
    get label() {
      return t('taskProperties.typeOption');
    },
  },
  {
    value: 'select_number' as const,
    get label() {
      return t('taskProperties.typeOptionNumber');
    },
  },
  {
    value: 'entity:USER' as const,
    get label() {
      return t('taskProperties.typeUser');
    },
  },
  {
    value: 'entity:DOCUMENT' as const,
    get label() {
      return t('taskProperties.typeDocument');
    },
  },
  {
    value: 'entity:CHANNEL' as const,
    get label() {
      return t('taskProperties.typeChannel');
    },
  },
  {
    value: 'entity:PROJECT' as const,
    get label() {
      return t('taskProperties.typeProject');
    },
  },
  {
    value: 'entity:CHAT' as const,
    get label() {
      return t('taskProperties.typeChat');
    },
  },
  {
    value: 'entity:TASK' as const,
    get label() {
      return t('taskProperties.typeTask');
    },
  },
  // { value: 'entity:COMPANY' as const, label: 'Company' }, NOT YET IMPLEMENTED
  {
    value: 'entity:THREAD' as const,
    get label() {
      return t('taskProperties.typeEmail');
    },
  },
  {
    value: 'entity:DATABASE_ROW' as const,
    get label() {
      return t('taskProperties.typeDatabaseRow');
    },
  },
  {
    value: 'entity' as const,
    get label() {
      return t('taskProperties.typeAnyEntity');
    },
  },
];
