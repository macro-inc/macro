import { formatLocale, interfaceLanguage, t } from '@app/lib/i18n';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '../identifiers';

const SYSTEM_OPTIONS: Record<string, { name: string; label: () => string }> = {
  [PROPERTY_OPTION_IDS.STATUS.BACKLOG]: {
    name: 'Backlog',
    label: () => t('viewMenus.backlog'),
  },
  [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED]: {
    name: 'Not Started',
    label: () => t('viewMenus.notStarted'),
  },
  [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS]: {
    name: 'In Progress',
    label: () => t('viewMenus.inProgress'),
  },
  [PROPERTY_OPTION_IDS.STATUS.IN_REVIEW]: {
    name: 'In Review',
    label: () => t('viewMenus.inReview'),
  },
  [PROPERTY_OPTION_IDS.STATUS.COMPLETED]: {
    name: 'Completed',
    label: () => t('viewMenus.completed'),
  },
  [PROPERTY_OPTION_IDS.STATUS.CANCELED]: {
    name: 'Canceled',
    label: () => t('viewMenus.canceled'),
  },
  [PROPERTY_OPTION_IDS.STATUS.DUPLICATE]: {
    name: 'Duplicate',
    label: () => t('viewMenus.duplicateStatus'),
  },
  [PROPERTY_OPTION_IDS.PRIORITY.URGENT]: {
    name: 'Urgent',
    label: () => t('viewMenus.urgent'),
  },
  [PROPERTY_OPTION_IDS.PRIORITY.HIGH]: {
    name: 'High',
    label: () => t('taskProperties.priorityHigh'),
  },
  [PROPERTY_OPTION_IDS.PRIORITY.MEDIUM]: {
    name: 'Medium',
    label: () => t('taskProperties.priorityMedium'),
  },
  [PROPERTY_OPTION_IDS.PRIORITY.LOW]: {
    name: 'Low',
    label: () => t('taskProperties.priorityLow'),
  },
};

/**
 * A built-in Status or Priority option's name in the interface language.
 * The server stores these names in English; when `name` is given and differs
 * from the built-in one (a renamed option), that name stays as it is.
 */
export function systemOptionLabel(
  optionId: string,
  name?: string
): string | undefined {
  const option = SYSTEM_OPTIONS[optionId];
  if (!option) return;
  if (name !== undefined && name !== option.name) return;
  return option.label();
}

const SYSTEM_PROPERTIES: Record<string, { name: string; label: () => string }> =
  {
    [SYSTEM_PROPERTY_IDS.ASSIGNEES]: {
      name: 'Assignees',
      label: () => t('tasksView.assignees'),
    },
    [SYSTEM_PROPERTY_IDS.STATUS]: {
      name: 'Status',
      label: () => t('viewMenus.status'),
    },
    [SYSTEM_PROPERTY_IDS.PRIORITY]: {
      name: 'Priority',
      label: () => t('viewMenus.priority'),
    },
    [SYSTEM_PROPERTY_IDS.DUE_DATE]: {
      name: 'Due Date',
      label: () => t('taskProperties.propertyDueDate'),
    },
    [SYSTEM_PROPERTY_IDS.START_DATE]: {
      name: 'Start Date',
      label: () => t('taskProperties.propertyStartDate'),
    },
    [SYSTEM_PROPERTY_IDS.PROJECT]: {
      name: 'Project',
      label: () => t('viewMenus.project'),
    },
    [SYSTEM_PROPERTY_IDS.PARENT_TASK]: {
      name: 'Parent Task',
      label: () => t('taskProperties.propertyParentTask'),
    },
    [SYSTEM_PROPERTY_IDS.SUBTASKS]: {
      name: 'Subtasks',
      label: () => t('taskProperties.propertySubtasks'),
    },
    [SYSTEM_PROPERTY_IDS.DEPENDS_ON]: {
      name: 'Blocked by',
      label: () => t('entityActions.taskBlockedBy'),
    },
    [SYSTEM_PROPERTY_IDS.BLOCKING]: {
      name: 'Blocking',
      label: () => t('entityActions.taskBlocking'),
    },
    [SYSTEM_PROPERTY_IDS.SOURCE]: {
      name: 'Source',
      label: () => t('taskProperties.propertySource'),
    },
    [SYSTEM_PROPERTY_IDS.TIME_LOGGED]: {
      name: 'Time logged',
      label: () => t('taskProperties.propertyTimeLogged'),
    },
    [SYSTEM_PROPERTY_IDS.RELEVANT_DOCUMENTS]: {
      name: 'Relevant Docs',
      label: () => t('taskProperties.propertyRelevantDocuments'),
    },
    [SYSTEM_PROPERTY_IDS.EFFORT]: {
      name: 'Effort',
      label: () => t('taskProperties.propertyEffort'),
    },
    [SYSTEM_PROPERTY_IDS.STORY_POINTS]: {
      name: 'Story Points',
      label: () => t('taskProperties.propertyStoryPoints'),
    },
    [SYSTEM_PROPERTY_IDS.COMPANIES]: {
      name: 'Companies',
      label: () => t('taskProperties.propertyCompanies'),
    },
    [SYSTEM_PROPERTY_IDS.CONTACTS]: {
      name: 'Contacts',
      label: () => t('taskProperties.propertyContacts'),
    },
    [SYSTEM_PROPERTY_IDS.SENDER]: {
      name: 'Sender',
      label: () => t('taskProperties.propertySender'),
    },
    [SYSTEM_PROPERTY_IDS.RECIPIENTS]: {
      name: 'Recipients',
      label: () => t('taskProperties.propertyRecipients'),
    },
    [SYSTEM_PROPERTY_IDS.SUBJECT]: {
      name: 'Subject',
      label: () => t('taskProperties.propertySubject'),
    },
  };

/** A property or its definition: a definition names itself by `id`. */
type NamedProperty = {
  displayName: string;
  propertyDefinitionId?: string;
  id?: string;
};

/**
 * A property's name in the interface language. Built-in properties are named
 * in English on the server; one whose name differs from the built-in name
 * (renamed) keeps it, as do every other property's names.
 */
export function propertyDisplayName(property: NamedProperty): string {
  const definitionId = property.propertyDefinitionId ?? property.id;
  const builtIn = definitionId ? SYSTEM_PROPERTIES[definitionId] : undefined;
  if (
    !builtIn ||
    builtIn.name.toLowerCase() !== property.displayName.toLowerCase()
  ) {
    return property.displayName;
  }
  return builtIn.label();
}

/**
 * A property's name inside a sentence ("Set due date…"): lowercase, except
 * in German, which capitalizes nouns.
 */
export function propertyNameInSentence(property: NamedProperty): string {
  const name = propertyDisplayName(property);
  return interfaceLanguage() === 'de'
    ? name
    : name.toLocaleLowerCase(formatLocale());
}
