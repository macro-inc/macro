/**
 * The Dockerfile a service image builds from. When the deploy has built the
 * service's binaries with nix (`USE_PREBUILT_SERVICE_BINARIES=true`, the
 * binaries in `prebuilt/`), each source Dockerfile maps to its `.prebuilt`
 * twin, which only copies them in.
 *
 * This file imports nothing, so a stack that pins its own Pulumi SDKs can use
 * it without loading the workspace's.
 */
export function effectiveDockerfile(dockerfile?: string): string | undefined {
  if (process.env.USE_PREBUILT_SERVICE_BINARIES !== 'true') {
    return dockerfile;
  }
  const key = dockerfile ?? 'docker/Dockerfile';
  const prebuilt = PREBUILT_DOCKERFILES[key];
  if (!prebuilt) {
    throw new Error(`No prebuilt Dockerfile mapping configured for ${key}`);
  }
  return prebuilt;
}

const PREBUILT_DOCKERFILES: { [key: string]: string } = {
  'docker/Dockerfile': 'docker/Dockerfile.prebuilt',
  'docker/Dockerfile.convert_service':
    'docker/Dockerfile.convert_service.prebuilt',
  'docker/Dockerfile.search_processing_service':
    'docker/Dockerfile.search_processing_service.prebuilt',
};
