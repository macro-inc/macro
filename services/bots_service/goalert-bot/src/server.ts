import { createAlertChannel } from './channel';
import { createGoAlertApi } from './goalert-api';
import { createApp } from './index';
import { createMemoryAlertStore } from './store';
import { createMemorySummaries } from './summary';

const PORT = parseInt(process.env.PORT || '8089', 10);

const requiredVars = [
  'BOT_TOKEN',
  'CHANNEL_ID',
  'ACTING_USER_ID',
  'WEBHOOK_SECRET',
  'GOALERT_URL',
  'GOALERT_API_KEY',
] as const;
for (const varName of requiredVars) {
  if (!process.env[varName]) {
    console.error(`Missing required environment variable: ${varName}`);
    process.exit(1);
  }
}

const channel = createAlertChannel({
  channelId: process.env.CHANNEL_ID!,
  botToken: process.env.BOT_TOKEN!,
  actingUserId: process.env.ACTING_USER_ID!,
  env: (process.env.MACRO_ENV as 'prod' | 'dev' | 'local') || 'prod',
});
const clock = () => new Date();
const app = createApp({
  webhookSecret: process.env.WEBHOOK_SECRET!,
  channel,
  store: createMemoryAlertStore(),
  summaries: createMemorySummaries(channel, clock),
  goalert: createGoAlertApi({
    baseUrl: process.env.GOALERT_URL!,
    apiKey: process.env.GOALERT_API_KEY!,
  }),
  clock,
});

const server = Bun.serve({
  port: PORT,
  // Work after the response (a page bundle's alert list) runs to completion
  // in this process.
  fetch: (request) =>
    app.fetch(
      request,
      {},
      {
        waitUntil: () => {},
        passThroughOnException: () => {},
        props: {},
      }
    ),
});

console.log(`goalert-bot listening on http://localhost:${server.port}`);
