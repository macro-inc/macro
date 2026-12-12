FROM oven/bun:1
WORKDIR /app

ARG GITHUB_PACKAGES_TOKEN
RUN echo '[install.scopes]\nmacro-inc = { token = "'${GITHUB_PACKAGES_TOKEN}'", url = "https://npm.pkg.github.com" }' > /root/.bunfig.toml

COPY . .
RUN bun install --frozen-lockfile

WORKDIR /app/services/lexical_service
RUN mkdir -p node_modules/@macro-inc \
  && ln -sfn /app/packages/lexical-core node_modules/@macro-inc/lexical-core \
  && ln -sfn /app/packages/email-renderer node_modules/@macro-inc/email-renderer

# Run a bundle, not the TS entry. Executing the unbundled TS under Bun
# evaluates the circular @lexical/* ESM imports in an order that triggers a TDZ
# ("Cannot access 'HeadingNode'/'ElementNode' before initialization");
# bundling orders the declarations, as wrangler/esbuild does for the worker.
# loro-crdt stays external: bundling it emits its .wasm as a second output
# file (breaking --outfile) and mis-wires the wasm instantiation at runtime.
# css-tree (via @macro-inc/email-renderer) stays external too: it reads its
# data files with a relative require (`../data/patch.json`), which a bundle
# resolves against its own path and fails at startup.
# The bundle lives under /app so the external imports resolve against
# /app/node_modules.
# The `bundle` script holds the flags; `bun run smoke:bundle` boots it in CI.
RUN bun run bundle --outfile=/app/server.bundle.js

EXPOSE 8096

CMD ["bun", "/app/server.bundle.js"]
