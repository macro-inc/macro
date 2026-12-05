-- Agent teammates' browsers egress through Macro's pool of residential
-- proxies (the team_agents crate's browser_proxies): each proxy is one static
-- exit IP Macro bought from a provider, leased to one agent at a time.

SET LOCAL lock_timeout = '5s';

-- team_agents is one row per agent teammate. Each column is nullable or has
-- a constant default: no table rewrite, and deployed writers still insert.
ALTER TABLE public.team_agents
    -- The country the agent's browser should exit in (ISO 3166-1 alpha-2,
    -- the crate's ProxyCountry): a preference the pool meets when it has a
    -- free proxy there. The United States until a team admin picks another.
    ADD COLUMN browser_proxy_country TEXT NOT NULL DEFAULT 'US',
    -- When the agent got in line for a proxy; NULL when it isn't waiting.
    -- Waiters are served oldest first and browse directly meanwhile.
    ADD COLUMN browser_proxy_waiting_since TIMESTAMPTZ,
    -- When the agent's computer last read or renewed its browser network. A
    -- waiter is served only while its computer asks; one that stopped keeps
    -- its place in line.
    ADD COLUMN browser_network_asked_at TIMESTAMPTZ,
    -- The proxy the agent leased last, which it prefers when it leases again
    -- so it keeps its exit IP. A hint, not a reference: no foreign key.
    ADD COLUMN browser_last_proxy_id UUID,
    -- SHA-256 of the computer's browser network key, the only credential
    -- the browser network routes take: issued with each enrollment, kept
    -- from the agent, cleared when the computer is released.
    ADD COLUMN browser_network_key_hash BYTEA;

-- The browser network routes find the agent by its key's hash.
CREATE UNIQUE INDEX team_agents_browser_network_key_hash_idx
    ON public.team_agents (browser_network_key_hash)
    WHERE browser_network_key_hash IS NOT NULL;

-- The waiting line, oldest first. Every computer browsing directly asks
-- whether a proxy freed up each time it renews, so the line is read often;
-- the index holds only waiters. team_agents is small (one row per agent
-- teammate), so building it under the ALTER's lock takes milliseconds.
CREATE INDEX team_agents_browser_proxy_waiting_idx
    ON public.team_agents (browser_proxy_waiting_since, user_id)
    WHERE browser_proxy_waiting_since IS NOT NULL;

-- One residential proxy. Its sign-in is KMS ciphertext bound to its id (the
-- `agent-browser-proxy` encryption context); the host and port are not
-- secret. Proxies are never deleted: a bad or lapsed one stays for the
-- record and comes back when a list import rotates it.
CREATE TABLE public.agent_browser_proxies (
    id UUID PRIMARY KEY,
    scheme TEXT NOT NULL CHECK (scheme IN ('http', 'https', 'socks5')),
    host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
    -- Where its exit IP is (ProxyCountry).
    country TEXT NOT NULL,
    -- The username and password, length-prefixed, encrypted directly by KMS.
    credentials_ciphertext BYTEA NOT NULL,
    kms_key_id TEXT NOT NULL,
    encryption_version SMALLINT NOT NULL,
    -- When the provider stops serving it, if it said; past it, it lapses.
    expires_at TIMESTAMPTZ,
    -- healthy: may be leased. bad: failed Macro's checks. lapsed: past
    -- expires_at.
    status TEXT NOT NULL DEFAULT 'healthy' CHECK (status IN ('healthy', 'bad', 'lapsed')),
    -- Failed checks in a row; a pass clears it.
    consecutive_failures SMALLINT NOT NULL DEFAULT 0,
    last_checked_at TIMESTAMPTZ,
    -- The agent leasing it, one proxy per agent. Removing the teammate ends
    -- its lease.
    lease_agent_id TEXT UNIQUE REFERENCES public.team_agents (user_id) ON DELETE SET NULL,
    leased_at TIMESTAMPTZ,
    -- The agent's computer renews every few minutes; a lease it stops
    -- renewing ends.
    lease_renewed_at TIMESTAMPTZ,
    -- Bumped on every new lease and every change of sign-in, country or
    -- expiry: a computer's renewal or failure report for an older one no
    -- longer applies, nor does a check started before it.
    generation BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- The host is stored lowercase, so one endpoint has one row.
    UNIQUE (host, port)
);

-- What happened to an agent's browser network, for its Activity: a lease
-- taken (leased, or moved after losing one), one ended (released), or the
-- agent browsing directly for want of a free proxy (direct). Removing the
-- teammate deletes its events.
CREATE TABLE public.agent_browser_network_events (
    -- UUIDv7, the page cursor's tiebreak.
    id UUID PRIMARY KEY,
    agent_id TEXT NOT NULL REFERENCES public.team_agents (user_id) ON DELETE CASCADE,
    at TIMESTAMPTZ NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('leased', 'moved', 'released', 'direct', 'resumed')),
    -- BrowserNetworkEventReason, when it says more than the kind.
    reason TEXT CHECK (
        reason IN (
            'none_free', 'unreachable', 'probe_failed', 'forwarder_exited', 'country', 'bad',
            'lapsed', 'stale', 'paused_grace'
        )
    ),
    -- The exit country, for a lease.
    country TEXT,
    -- For a computer's fallback: the id it gave it, recorded once.
    fallback_id UUID
);

-- An agent's events, newest first, paged by (at, id); also its newest event.
CREATE INDEX agent_browser_network_events_agent_idx
    ON public.agent_browser_network_events (agent_id, at DESC, id DESC);

-- A computer's fallback is recorded once, however often it reports it.
CREATE UNIQUE INDEX agent_browser_network_events_fallback_idx
    ON public.agent_browser_network_events (agent_id, fallback_id)
    WHERE fallback_id IS NOT NULL;
