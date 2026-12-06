# connect_api_connectors

## What it is

Connect's own MCP servers for apps whose connector is an API (Google Drive,
Tasks, Meet, Forms, YouTube, Slack, Autodesk, HighLevel), their vendor REST
clients, and Slack App Homes with their disconnect pages.

## Scope

- Owns: `inbound::ApiConnectorsState` (implements the gateway's
  `ApiConnectors`), `slack_home`, `outbound` REST clients, `domain`
  (`SlackHomeStore` port and Home models).
- Not here: grants and disconnects → `connect_core` ports, implemented by
  `connect_connections`; storage → `connect_store`.

## Boundaries

- Depends on `connect_core`, `connect_gateway`, `connect_registry`,
  `connect_site`; never on `connect_connections`.

## Gotchas

- Tools never log or record their arguments or results; a Home shows only
  the tool's name.
- Whole-app tests: `connect_server` (`api_connector_test`, `slack_home_test`).
