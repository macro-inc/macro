export type CallStatus = 'ATTENDED' | 'MISSED' | 'UNATTENDED';

export type DateRangeFilter = {
  gt?: string;
  gte?: string;
  lt?: string;
  lte?: string;
};

export type PropertyFilter = {
  propertyId: string;
  type: 'select' | 'entity';
  value: string;
};

export type PropertyValue = { type: 'select' | 'entity'; value: string };

type FilterFieldCompileKind = 'value' | 'unit' | 'dateRange';

export type FilterFieldMeta = {
  backend: string;
  notification?: 'done' | 'seen';
  compile?: FilterFieldCompileKind;
  formatValue?: (value: unknown) => unknown;
  domain?: unknown[];
};

function githubRepositoryId(value: unknown): number {
  if (
    (typeof value !== 'string' || !/^\d+$/.test(value)) &&
    typeof value !== 'number'
  ) {
    throw new RangeError(
      'GitHub repository ID must be a positive safe integer'
    );
  }
  const id = Number(value);
  if (!Number.isSafeInteger(id) || id <= 0) {
    throw new RangeError(
      'GitHub repository ID must be a positive safe integer'
    );
  }
  return id;
}

/*
 * When adding a filter, update FILTER_TARGETS and FilterTargetsMeta. New
 * targets also require TARGETS; entity targets additionally require
 * ENTITY_TARGETS, ENTITY_ID_BACKENDS, and ENTITY_ID_FIELDS.
 */
export const FILTER_TARGETS = {
  // df — documents / files / tasks
  df: {
    documentId: { backend: 'id' },
    documentProjectId: { backend: 'pid' },
    fileType: { backend: 'ft' },
    fileAssoc: { backend: 'fa' },
    subType: { backend: 'dst' },
    documentOwnerId: { backend: 'o' },
    documentSeen: {
      backend: 'ns',
      notification: 'seen',
      domain: [true, false],
    },
    documentDone: {
      backend: 'ns',
      notification: 'done',
      domain: [true, false],
    },
    documentImportance: { backend: 'imp', domain: [true, false] },
    isEmailAttachment: { backend: 'iea', domain: [true, false] },
    documentCreatedAt: { backend: 'ca', compile: 'dateRange' },
    documentUpdatedAt: { backend: 'ua', compile: 'dateRange' },
  },

  // calf — calendar events
  calf: {
    calendarEventId: { backend: 'id' },
    calendarEventSeen: {
      backend: 'ns',
      notification: 'seen',
      domain: [true, false],
    },
    calendarEventDone: {
      backend: 'ns',
      notification: 'done',
      domain: [true, false],
    },
  },

  // ef — email
  ef: {
    threadId: { backend: 'ThreadId' },
    emailLinkId: { backend: 'Owner' },
    emailProjectId: { backend: 'ProjectId' },
    // A Gmail label or Outlook category id; matches only in inboxes the
    // viewer owns or manages.
    emailLabel: { backend: 'Label' },
    emailSender: {
      backend: 'Sender',
      formatValue: (value) => ({ Partial: value }),
    },
    emailSenderAddress: {
      backend: 'Sender',
      formatValue: (value) => ({ Complete: value }),
    },
    emailRecipientAddress: {
      backend: 'Recipient',
      formatValue: (value) => ({ Complete: value }),
    },
    emailCcAddress: {
      backend: 'Cc',
      formatValue: (value) => ({ Complete: value }),
    },
    emailBccAddress: {
      backend: 'Bcc',
      formatValue: (value) => ({ Complete: value }),
    },
    // Exact domain of the address, e.g. `acme.com` (not `mail.acme.com`).
    emailSenderDomain: {
      backend: 'Sender',
      formatValue: (value) => ({ Domain: value }),
    },
    emailRecipientDomain: {
      backend: 'Recipient',
      formatValue: (value) => ({ Domain: value }),
    },
    emailCcDomain: {
      backend: 'Cc',
      formatValue: (value) => ({ Domain: value }),
    },
    emailBccDomain: {
      backend: 'Bcc',
      formatValue: (value) => ({ Domain: value }),
    },
    // Case-insensitive substring of any message subject; 1-200 characters.
    emailSubject: { backend: 'Subject' },
    emailSeen: { backend: 'Read', domain: [true, false] },
    emailDone: {
      backend: 'InboxVisible',
      formatValue: (value) => {
        if (typeof value !== 'boolean')
          throw new Error('Invalid mail done filter');
        return !value;
      },
      domain: [true, false],
    },
    emailImportance: { backend: 'Importance', domain: [true, false] },
    emailShared: { backend: 'Shared' },
    emailCalendarOnly: { backend: 'CalendarOnly', domain: [true, false] },
    emailAttachment: {
      backend: 'Attachment',
      domain: ['pdf', 'image', 'document'],
    },
    emailUpdatedAt: { backend: 'ua', compile: 'dateRange' },
  },

  // chanf — channels
  chanf: {
    channelId: { backend: 'ChannelId' },
    channelType: { backend: 'ChannelType' },
    channelSenderId: { backend: 'Sender' },
    channelSeen: {
      backend: 'NotificationState',
      notification: 'seen',
      domain: [true, false],
    },
    channelDone: {
      backend: 'NotificationState',
      notification: 'done',
      domain: [true, false],
    },
    channelImportance: { backend: 'Importance', domain: [true, false] },
    channelIsParticipant: { backend: 'IsParticipant', domain: [true, false] },
  },

  // cthf — channel threads
  cthf: {
    channelThreadChannelId: { backend: 'ChannelId' },
    channelThreadId: { backend: 'ThreadId' },
    channelThreadRootSenderId: { backend: 'RootSender' },
    channelThreadParticipantId: { backend: 'Participant' },
    channelThreadSeen: {
      backend: 'NotificationState',
      notification: 'seen',
      domain: [true, false],
    },
    channelThreadDone: {
      backend: 'NotificationState',
      notification: 'done',
      domain: [true, false],
    },
    channelThreadHasReplies: { backend: 'HasReplies', domain: [true, false] },
  },

  // cf — chats / agents
  cf: {
    chatId: { backend: 'cid' },
    chatOwnerId: { backend: 'o' },
    chatProjectId: { backend: 'pid' },
    chatSeen: { backend: 'ns', notification: 'seen', domain: [true, false] },
    chatDone: { backend: 'ns', notification: 'done', domain: [true, false] },
    chatCreatedAt: { backend: 'ca', compile: 'dateRange' },
    chatUpdatedAt: { backend: 'ua', compile: 'dateRange' },
  },

  // pf — folders / projects
  pf: {
    folderId: { backend: 'pid' },
    folderOwnerId: { backend: 'o' },
    folderSeen: { backend: 'ns', notification: 'seen', domain: [true, false] },
    folderDone: { backend: 'ns', notification: 'done', domain: [true, false] },
    folderCreatedAt: { backend: 'ca', compile: 'dateRange' },
    folderUpdatedAt: { backend: 'ua', compile: 'dateRange' },
    projectId: { backend: 'pid' },
  },

  // if — initiatives (task projects). Opt-in server-side: a query that says
  // nothing about them gets none, so this is not an entity target and
  // `confine` never nil-fills it; any literal here, a notification state
  // included, is what opts them in.
  if: {
    initiativeId: { backend: 'id' },
    initiativeSeen: {
      backend: 'ns',
      notification: 'seen',
      domain: [true, false],
    },
    initiativeDone: {
      backend: 'ns',
      notification: 'done',
      domain: [true, false],
    },
    includeInitiatives: { backend: 'inc', compile: 'unit' },
  },

  // callf — calls
  callf: {
    callId: { backend: 'CallId' },
    callChannelId: { backend: 'ChannelId' },
    callSpeakerId: { backend: 'Speaker' },
    callStatus: { backend: 'Status' },
    callAttended: { backend: 'Attended', domain: [true, false] },
  },

  // fef — foreign entities
  fef: {
    foreignEntityRecordId: { backend: 'id' },
    foreignEntitySource: { backend: 'fes' },
    foreignEntitySeen: {
      backend: 'ns',
      notification: 'seen',
      domain: [true, false],
    },
    foreignEntityDone: {
      backend: 'ns',
      notification: 'done',
      domain: [true, false],
    },
    foreignEntityIncludesMe: { backend: 'me', compile: 'unit' },
  },

  // ghprf — GitHub pull requests, narrowing fef to pull request records
  ghprf: {
    githubPullRequestRepositoryId: {
      backend: 'repo',
      formatValue: githubRepositoryId,
    },
    githubPullRequestAuthorId: { backend: 'au' },
    githubPullRequestStatus: { backend: 'st' },
    githubPullRequestInvolves: { backend: 'inv' },
    githubPullRequestReviewRequested: { backend: 'rr' },
    githubPullRequestDraft: { backend: 'draft', domain: [true, false] },
    githubPullRequestAssigneeId: { backend: 'as' },
    githubPullRequestLabel: { backend: 'lbl' },
    githubPullRequestReviewStatus: { backend: 'rs' },
    githubPullRequestReviewedBy: { backend: 'rb' },
    githubPullRequestSearch: { backend: 'search' },
  },

  // ccf — crm companies
  ccf: {
    crmCompanyId: { backend: 'id' },
    crmCompanyHidden: { backend: 'hidden', domain: [true, false] },
  },

  asf: {
    agentSessionId: { backend: 'id' },
    agentSessionOwnerId: { backend: 'o' },
    agentSessionSource: { backend: 'src' },
    agentSessionVisibility: { backend: 'vis' },
    includeAgentSessions: { backend: 'inc', compile: 'unit' },
  },

  // propf — properties
  propf: {
    properties: { backend: 'properties' },
  },
} satisfies Record<string, Record<string, FilterFieldMeta>>;

type FilterTargetsMeta = {
  // df — documents / files / tasks
  df: {
    documentId: string[];
    documentProjectId: string[];
    fileType: string[];
    fileAssoc: string[];
    subType: string[];
    documentOwnerId: string[];
    documentSeen: boolean;
    documentDone: boolean;
    documentImportance: boolean;
    isEmailAttachment: boolean;
    documentCreatedAt: DateRangeFilter;
    documentUpdatedAt: DateRangeFilter;
  };

  // calf — calendar events
  calf: {
    calendarEventId: string[];
    calendarEventSeen: boolean;
    calendarEventDone: boolean;
  };

  // ef — email
  ef: {
    threadId: string[];
    emailLinkId: string[];
    emailProjectId: string[];
    emailLabel: string[];
    emailSender: string[];
    emailSenderAddress: string[];
    emailRecipientAddress: string[];
    emailCcAddress: string[];
    emailBccAddress: string[];
    emailSenderDomain: string[];
    emailRecipientDomain: string[];
    emailCcDomain: string[];
    emailBccDomain: string[];
    emailSubject: string;
    emailSeen: boolean;
    emailDone: boolean;
    emailImportance: boolean;
    emailShared: 'exclude' | 'include' | 'only';
    emailCalendarOnly: boolean;
    emailAttachment: 'pdf' | 'image' | 'document';
    emailUpdatedAt: DateRangeFilter;
  };

  // chanf — channels
  chanf: {
    channelId: string[];
    channelType: string[];
    channelSenderId: string[];
    channelSeen: boolean;
    channelDone: boolean;
    channelImportance: boolean;
    channelIsParticipant: boolean;
  };

  // cthf — channel threads
  cthf: {
    channelThreadChannelId: string[];
    channelThreadId: string[];
    channelThreadRootSenderId: string[];
    channelThreadParticipantId: string[];
    channelThreadSeen: boolean;
    channelThreadDone: boolean;
    channelThreadHasReplies: boolean;
  };

  // cf — chats / agents
  cf: {
    chatId: string[];
    chatOwnerId: string[];
    chatProjectId: string[];
    chatSeen: boolean;
    chatDone: boolean;
    chatCreatedAt: DateRangeFilter;
    chatUpdatedAt: DateRangeFilter;
  };

  // pf — folders / projects
  pf: {
    folderId: string[];
    folderOwnerId: string[];
    folderSeen: boolean;
    folderDone: boolean;
    folderCreatedAt: DateRangeFilter;
    folderUpdatedAt: DateRangeFilter;
    projectId: string[];
  };

  // if — initiatives (task projects)
  if: {
    initiativeId: string[];
    initiativeSeen: boolean;
    initiativeDone: boolean;
    includeInitiatives: boolean;
  };

  // callf — calls
  callf: {
    callId: string[];
    callChannelId: string[];
    callSpeakerId: string[];
    callStatus: CallStatus;
    callAttended: boolean;
  };

  // fef — foreign entities
  fef: {
    foreignEntityRecordId: string[];
    foreignEntitySource: string[];
    foreignEntitySeen: boolean;
    foreignEntityDone: boolean;
    foreignEntityIncludesMe: boolean;
  };

  // ghprf — GitHub pull requests
  ghprf: {
    /** Numeric GitHub repository id. */
    githubPullRequestRepositoryId: string[];
    /** Numeric GitHub user id of the author. */
    githubPullRequestAuthorId: string[];
    githubPullRequestStatus: ('open' | 'closed' | 'merged')[];
    /** Numeric GitHub user id of someone involved. */
    githubPullRequestInvolves: string[];
    /** Numeric GitHub user id of a requested reviewer. */
    githubPullRequestReviewRequested: string[];
    githubPullRequestDraft: boolean;
    /** Numeric GitHub user id of an assignee. */
    githubPullRequestAssigneeId: string[];
    /** Label name. */
    githubPullRequestLabel: string[];
    githubPullRequestReviewStatus: (
      | 'none'
      | 'required'
      | 'approved'
      | 'changes_requested'
    )[];
    /** Numeric GitHub user id of someone who submitted a review. */
    githubPullRequestReviewedBy: string[];
    /** Text the title, `owner/repo`, number, or author login contains. */
    githubPullRequestSearch: string;
  };

  // ccf — crm companies
  ccf: {
    crmCompanyId: string[];
    crmCompanyHidden: boolean;
  };

  asf: {
    agentSessionId: string[];
    agentSessionOwnerId: string[];
    agentSessionSource: ('user' | 'agent' | 'routine')[];
    agentSessionVisibility: ('listed' | 'unlisted' | 'hidden')[];
    includeAgentSessions: boolean;
  };

  // propf — properties
  propf: {
    properties: PropertyFilter[];
  };
};

type FilterTargetsConfig = typeof FILTER_TARGETS;

export type FilterTargets = {
  [T in keyof FilterTargetsConfig]: {
    [K in keyof FilterTargetsConfig[T]]: T extends keyof FilterTargetsMeta
      ? K extends keyof FilterTargetsMeta[T]
        ? FilterTargetsMeta[T][K]
        : never
      : never;
  };
};

export type Target = keyof FilterTargets;

export const TARGETS: Target[] = [
  'df',
  'calf',
  'ef',
  'chanf',
  'cthf',
  'cf',
  'pf',
  'if',
  'callf',
  'fef',
  'ghprf',
  'ccf',
  'asf',
  'propf',
];

export type FieldsForTarget<T extends Target> = keyof FilterTargets[T] & string;

export type FieldKey = {
  [T in Target]: FieldsForTarget<T>;
}[Target];

export type EntityTarget = Exclude<Target, 'propf' | 'ghprf' | 'if'>;

export const ENTITY_TARGETS: EntityTarget[] = [
  'df',
  'calf',
  'ef',
  'chanf',
  'cthf',
  'cf',
  'pf',
  'callf',
  'fef',
  'ccf',
  'asf',
];

export const ENTITY_ID_BACKENDS: Record<EntityTarget, string> = {
  df: 'id',
  calf: 'id',
  ef: 'ThreadId',
  chanf: 'ChannelId',
  cthf: 'ChannelId',
  cf: 'cid',
  pf: 'pid',
  callf: 'CallId',
  fef: 'id',
  ccf: 'id',
  asf: 'id',
};

export const ENTITY_ID_FIELDS: Record<EntityTarget, string> = {
  df: 'documentId',
  calf: 'calendarEventId',
  ef: 'threadId',
  chanf: 'channelId',
  cthf: 'channelThreadChannelId',
  cf: 'chatId',
  pf: 'folderId',
  callf: 'callId',
  fef: 'foreignEntityRecordId',
  ccf: 'crmCompanyId',
  asf: 'agentSessionId',
};

export const NIL_ID = '00000000-0000-0000-0000-000000000000';
