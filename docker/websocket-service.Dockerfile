FROM oven/bun:1 AS base
WORKDIR /app

COPY services/websocket_service/package.json services/websocket_service/bun.lock* ./
RUN bun install --frozen-lockfile

COPY services/websocket_service/ .

EXPOSE 6969

CMD ["bun", "run", "start"]
