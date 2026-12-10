# team_agents_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`team_agents`](../AGENTS.md).

## Map

- `agent_addresses`: The addresses an agent teammate's brain reaches Macro at, as its computer sees them: each service's canonical…
- `agent_api_keys`: The agent's own API key, minted with the user API key service.
- `agent_git_repos`: Workspace repositories through agent_git_service's internal API.
- `billing_model_costs`: Agent teammates' model cost per day, from AI billing's usage reader, so an agent's costs are priced exactly as…
- `email_service_mail`: An agent's mailbox, read only, through email_service's internal gRPC API: what the agent's team admins see of it.
- `hosted_runtimes_computers`: The agent's computer through hosted_runtimes' normal purchase path.
- `http_proxy_prober`: Checks a residential proxy from Macro's side: a request to Macro's gateway through it.
- `kms_proxy_credentials`: Encrypting residential proxies' sign-ins with AWS KMS.
- `pg_activity`: Agents' status lines in `team_agent_activity`, and their changes from every replica over one `LISTEN` connecti…
- `pg_browser_proxies`: Postgres adapter for the residential proxy pool: `agent_browser_proxies`, the waiting line on `team_agents`, a…
- `pg_team_agents_repo`: Postgres adapter for agent teammate accounts.
- `setup_notices`: The `computer_setup` notification, through the notification ingress: how a computer's first setup ended (`host…
- `team_membership`: Team membership through the teams domain service.
