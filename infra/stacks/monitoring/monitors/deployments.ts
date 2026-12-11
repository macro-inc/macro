// ECS deployments that fail and roll back.
//
// New monitors, not adopted from the UI, so they are not `protect`ed.
//
// Deploys don't wait for ECS: stacks set `continueBeforeSteadyState`
// (infra/packages/resources/src/resources/ecs_deployment_defaults.ts), so
// `pulumi up` and the deploy job succeed before the rollout finishes. When the
// new tasks fail to start, the deployment circuit breaker rolls the service
// back to its previous task definition and the old build keeps serving. Nothing
// else fails, so without these monitors a release can silently not ship.
//
// The Datadog AWS integration ingests ECS service events from every cluster as
// `source:amazon_ecs` events. A circuit-breaker failure posts
// "(service <name>) (deployment ecs-svc/<id>) deployment failed: tasks failed to
// start." next to "rolling back to deployment ...", tagged `clustername` and
// `ecs_service`. Several clusters carry no `environment` tag, so the cluster
// name tells dev from prod. Renaming a cluster away from `dev` moves its
// service into the prod monitor.
import * as datadog from '@pulumi/datadog';
import { goalertWebhooks } from '../goalert';
import { notify, RENOTIFY_MINUTES } from '../notify';

const FAILED = 'source:amazon_ecs \\"deployment failed\\"';
const DEV_CLUSTERS = 'clustername:*dev*';

function deploymentFailed(environment: 'prod' | 'dev'): datadog.Monitor {
  const scope =
    environment === 'prod'
      ? `${FAILED} -${DEV_CLUSTERS}`
      : `${FAILED} ${DEV_CLUSTERS}`;
  const suffix = environment === 'prod' ? '' : '-dev';
  const label = environment === 'prod' ? '[PROD]' : '[DEV]';

  return new datadog.Monitor(
    `ecs-deployment-failed${suffix}`,
    {
      name: `${label} ECS deployment failed and rolled back`,
      type: 'event-v2 alert',
      query: `events("${scope}").rollup("count").by("clustername,ecs_service").last("30m") > 0`,
      message: `{{#is_alert}}ECS rolled \`{{ecs_service.name}}\` in \`{{clustername.name}}\` back to its previous task definition: the new tasks failed to start.{{/is_alert}}

The deploy job reported success, but the previous build is still serving.
Read the failed tasks' stopped reason in the ECS console and the service's logs
from the new task family (a startup crash exits before the first request).

- [ECS events](https://us5.datadoghq.com/event/explorer?query=source%3Aamazon_ecs%20%22deployment%20failed%22)

${notify({ pages: false, environment })}`,
      tags: [`env:${environment}`, 'integration:amazon_ecs'],
      priority: '3',
      monitorThresholds: { critical: '0' },
      renotifyInterval: RENOTIFY_MINUTES,
      // A quiet window means no failed deployment, not missing data.
      onMissingData: 'default',
      includeTags: true,
      notifyAudit: false,
    },
    { dependsOn: goalertWebhooks }
  );
}

export const ecsDeploymentFailed = deploymentFailed('prod');
export const ecsDeploymentFailedDev = deploymentFailed('dev');
