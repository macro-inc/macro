import { z } from 'zod';

/**
 * The one GraphQL query the bot runs against GoAlert. A GoAlert API key is
 * bound to its query: create the key (Admin → API Keys, role User) with this
 * text exactly. Requests send only variables, and GoAlert runs the key's query.
 */
export const UNACKNOWLEDGED_ALERTS_QUERY = `query UnacknowledgedAlerts($serviceID: ID!) {
  alerts(input: { filterByServiceID: [$serviceID], filterByStatus: [StatusUnacknowledged], sort: dateIDReverse, first: 10 }) {
    nodes { alertID summary }
    pageInfo { hasNextPage }
  }
}`;

const REQUEST_TIMEOUT_MS = 5000;

const responseSchema = z.object({
  data: z.object({
    alerts: z.object({
      nodes: z.array(z.object({ alertID: z.number(), summary: z.string() })),
      pageInfo: z.object({ hasNextPage: z.boolean() }),
    }),
  }),
});

const errorsSchema = z.object({
  errors: z.array(z.object({ message: z.string() })).min(1),
});

/** A service's newest unacknowledged alerts, and whether there are more. */
export type UnacknowledgedAlerts = {
  alerts: { alertId: number; summary: string; url: string }[];
  more: boolean;
};

/** Read-only GoAlert lookups. Every method throws on failure. */
export type GoAlertApi = {
  unacknowledgedAlerts(serviceId: string): Promise<UnacknowledgedAlerts>;
};

export type GoAlertApiConfig = {
  /** GoAlert's public URL, `https://oncall.macro-internal.com`. */
  baseUrl: string;
  /** A GoAlert API key bound to UNACKNOWLEDGED_ALERTS_QUERY. */
  apiKey: string;
};

export function createGoAlertApi(config: GoAlertApiConfig): GoAlertApi {
  return {
    async unacknowledgedAlerts(serviceId) {
      const response = await fetch(`${config.baseUrl}/api/graphql`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${config.apiKey}`,
          'content-type': 'application/json',
        },
        body: JSON.stringify({ variables: { serviceID: serviceId } }),
        signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
      });
      if (!response.ok) {
        throw new Error(`GoAlert GraphQL answered HTTP ${response.status}`);
      }
      const body: unknown = await response.json();
      const errors = errorsSchema.safeParse(body);
      if (errors.success) {
        throw new Error(
          `GoAlert GraphQL: ${errors.data.errors.map((error) => error.message).join('; ')}`
        );
      }
      const { alerts } = responseSchema.parse(body).data;
      return {
        alerts: alerts.nodes.map((node) => ({
          alertId: node.alertID,
          summary: node.summary,
          url: `${config.baseUrl}/alerts/${node.alertID}`,
        })),
        more: alerts.pageInfo.hasNextPage,
      };
    },
  };
}
