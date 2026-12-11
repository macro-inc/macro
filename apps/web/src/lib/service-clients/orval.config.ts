import { defineConfig } from 'orval';

export default defineConfig({
  authService: {
    output: {
      client: 'fetch',
      target: './service-auth/generated/client.ts',
      schemas: './service-auth/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-auth/openapi.json',
    },
  },
  calendarService: {
    output: {
      client: 'fetch',
      target: './service-calendar/generated/client.ts',
      schemas: './service-calendar/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-calendar/openapi.json',
    },
  },
  cognitionService: {
    output: {
      client: 'fetch',
      target: './service-cognition/generated/client.ts',
      schemas: './service-cognition/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-cognition/openapi.json',
      // Existing spec has duplicate operationId `get_state_handler`; match Orval v7 behavior.
      unsafeDisableValidation: true,
    },
  },
  connectionGateway: {
    output: {
      client: 'fetch',
      target: './service-connection/generated/client.ts',
      schemas: './service-connection/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-connection/openapi.json',
    },
  },
  contactService: {
    output: {
      client: 'fetch',
      target: './service-contacts/generated/client.ts',
      schemas: './service-contacts/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-contacts/openapi.json',
    },
  },
  emailService: {
    output: {
      client: 'fetch',
      target: './service-email/generated/client.ts',
      schemas: './service-email/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-email/openapi.json',
    },
  },

  notificationService: {
    output: {
      client: 'zod',
      mode: 'split',
      target: './service-notification/generated/zod.ts',
      schemas: './service-notification/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-notification/openapi.json',
    },
  },
  organization: {
    output: {
      client: 'zod',
      mode: 'split',
      target: './service-organization/generated/zod.ts',
      schemas: './service-organization/generated/schemas',
      formatter: 'biome',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-organization/openapi.json',
    },
  },
  propertiesService: {
    output: {
      client: 'zod',
      mode: 'split',
      target: './service-properties/generated/zod.ts',
      schemas: './service-properties/generated/schemas',
      indexFiles: false,
      formatter: 'biome',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-properties/openapi.json',
    },
  },
  scheduledActionService: {
    output: {
      client: 'fetch',
      target: './service-scheduled-action/generated/client.ts',
      schemas: './service-scheduled-action/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-scheduled-action/openapi.json',
    },
  },
  searchService: {
    output: {
      client: 'fetch',
      target: './service-search/generated/client.ts',
      schemas: './service-search/generated/models',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-search/openapi.json',
    },
  },
  staticFileService: {
    output: {
      client: 'fetch',
      target: './service-static-files/generated/client.ts',
      schemas: './service-static-files/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-static-files/openapi.json',
    },
  },
  storageService: {
    output: {
      client: 'zod',
      mode: 'split',
      target: './service-storage/generated/zod.ts',
      schemas: './service-storage/generated/schemas',
      formatter: 'biome',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-storage/openapi.json',
      filters: {
        mode: 'exclude',
        // Webhook delivery-event schemas: in the spec for the SDK's event
        // typegen (js/sdk derives its EventName/EventPayload types from
        // them); the app never consumes webhook deliveries.
        schemas: [
          /^WebhookEvent$/,
          /^WebhookValidationTestEvent$/,
          /^DocumentTopicEvent$/,
          /^ChannelTopicEvent$/,
          /^Document(Created|Updated|Deleted|Copied)Metadata$/,
          /^Channel(Created|Updated|Deleted|PictureChanged)Metadata$/,
          /^ChannelParticipant(Added|Removed)Metadata$/,
          /^MessageTopicEvent$/,
          /^Message(Posted|Patched|Deleted|Mentioned)Metadata$/,
          /^MessageAttachment(Created|Removed)Metadata$/,
          /^MessageReaction(Added|Removed)Metadata$/,
          /^MessageEventAttachment$/,
          /^ChannelEventAttachment$/,
          /^ChannelSender$/,
          // Each family's public event union (DocumentPublicEvent includes
          // the excluded DocumentTopicEvent).
          /PublicEvent$/,
        ],
      },
    },
  },
  syncService: {
    output: {
      formatter: 'biome',
      // Keep the existing transport for binary payloads and permission tokens.
      // Generate shared HTTP models alongside the Bebop websocket schema.
      schemas: './service-sync/generated/http/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-sync/openapi.json',
    },
  },
  unfurlService: {
    output: {
      client: 'fetch',
      target: './service-unfurl/generated/client.ts',
      schemas: './service-unfurl/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-unfurl/openapi.json',
      // Existing spec has empty `responses` on `/proxy`; match Orval v7 behavior.
      unsafeDisableValidation: true,
    },
  },
  agentHarnessService: {
    output: {
      client: 'fetch',
      target: './service-agent-harness/generated/client.ts',
      schemas: './service-agent-harness/generated/schemas',
      override: {
        useDates: false,
      },
    },
    input: {
      target: './service-agent-harness/openapi.json',
    },
  },
});
