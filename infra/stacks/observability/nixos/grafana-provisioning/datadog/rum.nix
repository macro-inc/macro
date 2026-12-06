# infra/stacks/monitoring/monitors/rum.ts
{ ... }:
{
  source = "monitors/rum.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "web-app-source-errors-prod";
      datadogId = 1189349;
      route = "page";
      name = "[PROD] Web-App Source Error";
      status = "not-ported";
      reason = "It counts distinct RUM views with source errors against all views, and nothing in Grafana records browser views: the web app's telemetry has no RUM equivalent there. Datadog has no data for it either (the monitor shows No Data).";
    }
    {
      monitor = "web-app-errors-staging";
      datadogId = 1177082;
      route = "silent";
      name = "[STAGING] Web-App Increased Error Count";
      status = "not-ported";
      reason = "It counts every browser error Datadog RUM collects on pages under staging.macro.com, which runs the production build. The web app's own telemetry in Loki has only the errors the app reports, with no page host to tell staging from production, and reaches the cluster from development builds only. Porting needs the browser's error records with their page host.";
    }
  ];
}
