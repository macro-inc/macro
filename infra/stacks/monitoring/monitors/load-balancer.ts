// Application load balancers.
//
// Adopted from monitors created by hand in the Datadog UI. Do not edit a
// monitor here and in the UI at the same time — this file wins on deploy.
import { adopted } from '../adopted';
import { notify } from '../notify';

// https://us5.datadoghq.com/monitors/1062605
// Excludes the intentionally scaled-to-zero legacy macro-gql-service-prod ALB,
// which returns ELB 503s to residual traffic with zero registered targets.
// Uses `resolve` on missing data because CloudWatch omits HTTPCode_ELB_5XX_Count
// (and RequestCount on idle ALBs) when counts are zero; `show_no_data` froze
// triggered groups in Alert instead of sending a recovery.
adopted('alb-non-200-responses', {
  name: '[PROD] Load Balancer Non-200 Responses',
  type: 'query alert',
  query:
    'sum(last_1h):(sum:aws.applicationelb.httpcode_elb_5xx{(level:prod OR environment:prod*) AND NOT loadbalancer:app/macro-gql-service-lb-prod/56da482c282f5e77} by {loadbalancer}.as_count() / sum:aws.applicationelb.request_count{(level:prod OR environment:prod*) AND NOT loadbalancer:app/macro-gql-service-lb-prod/56da482c282f5e77} by {loadbalancer}.as_count()) * 100 > 90',
  message: `Detected a high number of non-200 responses for ALB {{loadbalancer.name}}

${notify({ pages: true })}`,
  monitorThresholds: {
    critical: '90',
    warning: '60',
  },
  onMissingData: 'resolve',
  notifyAudit: false,
  includeTags: false,
  newGroupDelay: 0,
  evaluationDelay: 900,
  requireFullWindow: false,
});

// https://us5.datadoghq.com/monitors/16891631
adopted('alb-low-healthy-hosts', {
  name: 'Application load balancer low healthy host count',
  type: 'query alert',
  query:
    'avg(last_1h):abs(avg:aws.applicationelb.healthy_host_count{*} by {loadbalancer}) <= 0.25',
  message: `The application load balancer for {{loadbalancer.name}} has low healthy host count.

${notify({ pages: true })}`,
  monitorThresholds: {
    critical: '0.25',
  },
  onMissingData: 'default',
  notifyAudit: false,
  includeTags: true,
  newGroupDelay: 60,
  evaluationDelay: 900,
});

// https://us5.datadoghq.com/monitors/16891718
// Prod only, as the 5xx monitor above, and not the two legacy document ALBs
// (compare and convert), whose rare slow requests averaged over a quiet hour
// crossed 3s with nothing failing. Per target group, and not the gateway's
// convert-service target group: its conversions answer in about 80s by
// design, so averaged into the gateway's whole load balancer they pushed a
// quiet hour past 3s with every other service fast.
adopted('alb-high-response-time', {
  name: 'High average response time for alb {{loadbalancer.name}} target group {{targetgroup.name}}',
  type: 'query alert',
  query:
    'avg(last_1h):avg:aws.applicationelb.target_response_time.average{(level:prod OR environment:prod*) AND NOT name:proxy-service-alb-prod-153de67 AND NOT name:store-service-alb-prod-4db6301 AND NOT loadbalancer:app/macro-compare-service-lb/1403c0c4572b1193 AND NOT loadbalancer:app/macro-convert-service-lb/6ea37176f7f205ca AND NOT targetgroup:targetgroup/prod-convert-service-tg/*} by {loadbalancer,targetgroup} > 3',
  message: `Target group {{targetgroup.name}} behind load balancer {{loadbalancer.name}} has a high average response time

${notify({ pages: false })}`,
  monitorThresholds: {
    critical: '3',
  },
  onMissingData: 'default',
  notifyAudit: false,
  includeTags: true,
  newGroupDelay: 60,
  evaluationDelay: 900,
});
