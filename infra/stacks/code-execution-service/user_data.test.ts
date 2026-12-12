import { describe, expect, test } from 'bun:test';
import { renderUserData } from './user_data';

const IMAGE =
  '569036502058.dkr.ecr.us-east-1.amazonaws.com/code-execution-service-dev@sha256:0123abcd';

const userData = renderUserData({
  region: 'us-east-1',
  stack: 'dev',
  imageUri: IMAGE,
  logGroupName: '/macro/code-execution-service/dev',
  dopplerSecretId: '/doppler-sync/code-execution-service/dev/doppler',
  telemetryTokenSecretId: 'observability/dev-ingest',
  alloyImage: 'grafana/alloy:v1@sha256:feed',
  alloyConfig: 'logging { level = "warn" }\n',
});

describe('renderUserData', () => {
  test('matches the snapshot', () => {
    expect(userData).toMatchSnapshot();
  });

  test('refuses the metadata service to every non-root uid, and all traffic to sandbox uids', () => {
    expect(userData).toContain(
      'iptables -I OUTPUT -d 169.254.169.254 -m owner ! --uid-owner 0 -j REJECT'
    );
    expect(userData).toContain(
      '$table -I OUTPUT -m owner --uid-owner 200000-200063 -j REJECT'
    );
    expect(userData).toContain('for table in iptables ip6tables; do');
    // On every boot, before Docker starts the containers again.
    expect(userData).toContain('Before=docker.service');
    expect(userData).toContain(
      'systemctl enable --now code-execution-firewall.service\nsystemctl enable --now docker'
    );
  });

  test('runs the service privileged in a private cgroup namespace through its entrypoint', () => {
    const run = userData.slice(
      userData.indexOf('docker run -d --name code-execution')
    );
    for (const flag of [
      '--privileged',
      '--cgroupns=private',
      '--network host',
      '--restart always',
      '--stop-timeout 45',
      '-e APP_SECRETS_JSON',
      '-e ENVIRONMENT=dev',
      '-e OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4317',
      '--log-driver awslogs',
      '--entrypoint /app/code-execution-entrypoint.sh',
      '--read-only',
      '--tmpfs /run:rw,nosuid,nodev,noexec,mode=0755,size=128m',
      '--tmpfs /tmp:rw,nosuid,nodev,noexec,size=64m',
    ]) {
      expect(run).toContain(flag);
    }
    expect(run).toContain(`${IMAGE} /app/svc`);
  });

  test('pulls the image by digest and logs in to its registry only', () => {
    expect(userData).toContain(`docker pull ${IMAGE}`);
    expect(userData).toContain(
      '--password-stdin 569036502058.dkr.ecr.us-east-1.amazonaws.com'
    );
  });

  test('starts the service before Alloy, and Alloy in the background', () => {
    const service = userData.indexOf('docker run -d --name code-execution');
    const alloy = userData.indexOf('docker pull grafana/alloy');
    expect(service).toBeGreaterThan(-1);
    expect(alloy).toBeGreaterThan(service);
    // The Docker Hub pull runs in a transient unit, never in user data itself.
    expect(userData).toContain(
      'systemd-run --no-block --unit code-execution-alloy --property Type=oneshot /usr/local/sbin/code-execution-alloy'
    );
    expect(userData.indexOf("<<'ALLOY_SCRIPT'")).toBeLessThan(alloy);
    expect(userData.indexOf('\nALLOY_SCRIPT\n')).toBeGreaterThan(alloy);
  });

  test('keeps secrets out of user data and the environment of later commands', () => {
    expect(userData).not.toMatch(/INTERNAL_RPC_/);
    expect(userData).toContain('unset APP_SECRETS_JSON');
    expect(userData).toContain('unset GRAFANA_OTLP_TOKEN');
  });

  test('logs what the sandbox self-test needs from the kernel', () => {
    expect(userData).toContain('/sys/kernel/security/lsm');
    expect(userData).toContain('sysctl -n user.max_user_namespaces');
  });
});
