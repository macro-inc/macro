# Macro Connect Slack beta

Ten minutes, start to finish.

**What it is.** Macro Connect gives your AI tool (Claude Code, Cursor,
Claude Desktop) access to your Slack through Slack's own OAuth: search
messages, read channels and threads, look people up, post when you ask it to.
You approve it in Slack; you can remove it any time.

**What we ask.** Install it in your own Slack workspace (a real one your team
uses, not a sandbox), use it from your AI tool on real work for a few minutes,
and keep it installed through Slack's Marketplace review, about 4 months. Slack
only lists apps that real teams use, and your workspace staying installed is
what counts. Swapping installs with us? We keep yours installed as long.

**What we keep.** Your Slack token, encrypted, so your AI tool's calls work.
Which tool was used, whether it worked, and when. Never message contents.

You got two things from us: your **user id** (`<TESTER_ID>` below) and your
**key** (starts with `ck_`). The key is a password: don't paste it anywhere
public.

## 1. Install the app in your Slack

In a terminal, with your key in place of `ck_...`:

```sh
export MACRO_CONNECT_KEY='ck_...'
curl -s -X POST https://connect.dev.macro.com/v1/connect-sessions \
  -H "Authorization: Bearer $MACRO_CONNECT_KEY" \
  -H 'Content-Type: application/json' \
  -d '{"external_user_id":"<TESTER_ID>","app_id":"slack"}'
```

Open the `connect_url` it prints within 10 minutes (run it again for a fresh
one). Slack asks where to install: pick **your** workspace in the top-right
picker, then **Allow**. It says "App not approved by Slack": that's expected,
the listing is what this beta is for. You land on a page that says "Slack is
connected".

## 2. Add it to your AI tool

Your endpoint:

```
https://connect.dev.macro.com/v1/users/<TESTER_ID>/mcp/slack
```

**Claude Code**

```sh
claude mcp add --transport http -s user macro-connect-slack \
  https://connect.dev.macro.com/v1/users/<TESTER_ID>/mcp/slack \
  --header "Authorization: Bearer $MACRO_CONNECT_KEY"
```

`claude mcp list` should show `macro-connect-slack ... ✔ Connected`.

**Cursor**: Settings > MCP > Add new MCP server, or put this in
`~/.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "macro-connect-slack": {
      "url": "https://connect.dev.macro.com/v1/users/<TESTER_ID>/mcp/slack",
      "headers": { "Authorization": "Bearer ck_..." }
    }
  }
}
```

**Claude Desktop**: Settings > Developer > Edit Config, add to
`claude_desktop_config.json`, restart Claude Desktop (needs Node.js):

```json
{
  "mcpServers": {
    "macro-connect-slack": {
      "command": "npx",
      "args": [
        "-y", "mcp-remote",
        "https://connect.dev.macro.com/v1/users/<TESTER_ID>/mcp/slack",
        "--header", "Authorization:${MACRO_CONNECT_AUTH}"
      ],
      "env": { "MACRO_CONNECT_AUTH": "Bearer ck_..." }
    }
  }
}
```

## 3. Use it

Ask your AI tool something real. "What did my team decide about X in Slack
this week?", "Summarize #general since Monday", "Who's the right person to ask
about Y?". Then open **Macro Connect** under Apps in Slack: its Home tab shows
what your agent did (tool and time, never contents) and a Disconnect button.

Heads up: until Slack lists the app, Slack limits unlisted apps to slow channel
history reads, so the tool leans on search. If something's slow or wrong, tell
us. That's the point.

## 4. Tell us

Reply where you got your key (or the feedback form, if one came with your
invite): what worked, what was slow or wrong.

## Removing it

Home tab > Disconnect, or remove "Macro Connect" in your workspace's app
settings. Questions: connect@macro.com.
