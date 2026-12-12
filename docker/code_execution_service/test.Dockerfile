# syntax=docker/dockerfile:1
# The sandbox tests' container (`just code-sandbox-test`): what the service's
# image installs for sandboxes, without the service. The tests and
# code_sandbox_init are mounted in from the host's build.
FROM denoland/deno:2.9.6 AS deno
FROM debian:trixie-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends bubblewrap libseccomp2 ca-certificates \
  && apt-get clean \
  && rm -rf /var/lib/apt/lists/*
COPY --from=deno /usr/bin/deno /usr/local/bin/deno
