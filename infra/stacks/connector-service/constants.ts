// Sizes, counts, retention and protections: identical in dev and prod, so
// they live here, never in stack config.

/** The private API (`PORT`), behind the NLB. */
export const PRIVATE_PORT = 8080;
/** The hosted pages (`PUBLIC_PORT`), behind the ALB. */
export const PUBLIC_PORT = 8081;
export const TLS_PORT = 443;
export const HTTP_PORT = 80;

/** Paths the public ALB forwards; every other path is a 404 at the listener. */
/** `/installed` is where a marketplace install lands (the core redirects there). */
export const PUBLIC_PATHS = [
  '/connect/*',
  '/v1/oauth/*',
  '/installed',
  '/health',
] as const;
/** WAF rate limit: requests per IP in each 5-minute window on these paths. */
export const RATE_LIMITED_PATH_PREFIXES = ['/connect/', '/v1/oauth/'] as const;
export const RATE_LIMIT_PER_5_MINUTES = 300;
export const WAF_LOG_RETENTION_DAYS = 90;
/** How long the public certificate waits for its (pre-existing) validation records. */
export const CERTIFICATE_VALIDATION_TIMEOUT = '15m';

/** Fargate task size (vCPU units and MiB) and the service container's share. */
export const TASK_CPU = 1024;
export const TASK_MEMORY = 2048;
export const SERVICE_CPU = 512;
export const SERVICE_MEMORY = 1024;
/** Never fewer tasks than this, one per zone at least; autoscaling up to MAX. */
export const MIN_TASKS = 2;
export const MAX_TASKS = 4;

/** The one-off migration task. */
export const MIGRATION_CPU = 256;
export const MIGRATION_MEMORY = 512;
export const MIGRATION_LOG_RETENTION_DAYS = 90;
/** How long a deploy waits for the migration task before failing. */
export const MIGRATION_TIMEOUT_SECONDS = 1800;
