#!/usr/bin/env bash
# Record again what each live app's vendor really does, into
# crates/connect_vendor_mock/observations/<app>/{metadata,token_error}.json, so
# the mocks keep imitating real behaviour. See connect/docs/testing.md.
#
# Usage: connect/tooling/calibrate.sh [--dry-run] [app ...]
# No apps named means every live app in crates/connect_registry/apps. --dry-run prints each
# app's first request and sends nothing.
#
# Polite by construction, because these are other people's production servers:
#   - one request of each kind per vendor: an MCP initialize, its
#     protected-resource metadata, its authorization-server metadata, and one
#     refused refresh. A second metadata URL is tried only when the first
#     isn't there. Apps that share an authorization server or token endpoint
#     (Google's, Atlassian's) share its one recording.
#   - one request at a time, a 2-second pause between apps, a 15-second
#     timeout, no retries, and a User-Agent that says who is asking.
#   - no credentials: the refused refresh sends a client ID and a token that
#     are plainly fake, which is what token_error.json records the answer to.
#
# A person runs this, then reads the diff. Never CI on a pull request, never
# the nightly, never a fuzzer: real vendors are not fuzzed.
#
# Environment (for trying the script against a stand-in on 127.0.0.1):
#   CALIBRATE_REGISTRY_DIR   app definitions (default: <repo>/crates/connect_registry/apps)
#   CALIBRATE_OUT_DIR        where to write (default: <repo>/crates/connect_vendor_mock/observations)
#   CALIBRATE_TENANT         the test account for an app whose mcp_url has {tenant}
#                            (Zendesk: macro-10283)
set -euo pipefail

if [[ -n "${CI:-}" || -n "${GITHUB_ACTIONS:-}" || -n "${CONNECT_FUZZ_ITERS:-}" || -n "${CONNECT_FUZZ_SEED:-}" ]]; then
  echo "calibrate.sh talks to real vendors: it does not run in CI or under fuzzing" >&2
  exit 2
fi

root="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
registry="${CALIBRATE_REGISTRY_DIR:-$root/crates/connect_registry/apps}"
out="${CALIBRATE_OUT_DIR:-$root/crates/connect_vendor_mock/observations}"
user_agent="MacroConnect-calibrate/1 (+https://connect.macro.com; connect@macro.com)"
pause_seconds=2
timeout_seconds=15
fake_client_id="macro-connect-calibration-not-a-real-client"
fake_refresh_token="macro-connect-calibration-not-a-real-token"
token_error_request="refresh_token grant, unknown client and token"
initialize='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"macro-connect-calibrate","version":"1"}}}'

dry_run=false
apps=()
for argument in "$@"; do
  case "$argument" in
    --dry-run) dry_run=true ;;
    -*)
      echo "usage: $0 [--dry-run] [app ...]" >&2
      exit 2
      ;;
    *) apps+=("$argument") ;;
  esac
done

for tool in curl jq; do
  command -v "$tool" >/dev/null || {
    echo "$tool is required" >&2
    exit 2
  }
done

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# A top-level string value from an app.toml: toml_value <file> <key>.
toml_value() {
  sed -n "s/^$2 = \"\(.*\)\"\$/\1/p" "$1" | head -n 1
}

origin_of() {
  local rest="${1#*://}"
  printf '%s://%s' "${1%%://*}" "${rest%%/*}"
}

# The URL's path without a trailing slash; empty for the root.
path_of() {
  local rest="${1#*://}"
  [[ "$rest" == */* ]] || return 0
  rest="/${rest#*/}"
  rest="${rest%%\?*}"
  printf '%s' "${rest%/}"
}

# Vendors are asked over HTTPS only; plain HTTP is for a local stand-in.
allowed_url() {
  [[ "$1" == https://* || "$1" == http://127.0.0.1:* ]]
}

# request <name> <curl args...>: one request. Leaves <name>.status,
# <name>.headers, and <name>.body in $work; fails when nothing answered.
request() {
  local name="$1" url="${*: -1}"
  shift
  allowed_url "$url" || {
    echo "  refusing $url: not HTTPS" >&2
    return 1
  }
  curl -sS -m "$timeout_seconds" -A "$user_agent" \
    -D "$work/$name.headers" -o "$work/$name.body" -w '%{http_code}' \
    "$@" >"$work/$name.status" || {
    echo "  no answer from $url" >&2
    return 1
  }
}

# The first value of a response header, without its line ending; empty when absent.
header_of() {
  sed -n "s/^$2:[[:space:]]*//Ip" "$work/$1.headers" | head -n 1 | tr -d '\r'
}

# get_json <name> <url>: a GET that succeeds only on a 200 with a JSON object.
get_json() {
  request "$1" -H 'accept: application/json' "$2" || return 1
  [[ "$(cat "$work/$1.status")" == 200 ]] && jq -e 'type == "object"' "$work/$1.body" >/dev/null 2>&1
}

# Protected-resource metadata (RFC 9728) for an MCP URL, into <app>.pr.json:
# where the challenge points, else the well-known URL for the path, else the
# origin's (connect/docs/probing.md step 3).
protected_resource() {
  local app="$1" mcp_url="$2" challenge="$3" url
  local hinted origin path
  hinted="$(sed -n 's/.*resource_metadata="\([^"]*\)".*/\1/p' <<<"$challenge")"
  origin="$(origin_of "$mcp_url")"
  path="$(path_of "$mcp_url")"
  local candidates=()
  [[ -z "$hinted" ]] || candidates+=("$hinted")
  [[ -n "$hinted" || -z "$path" ]] || candidates+=("$origin/.well-known/oauth-protected-resource$path")
  [[ -n "$hinted" ]] || candidates+=("$origin/.well-known/oauth-protected-resource")
  for url in "${candidates[@]}"; do
    if get_json "$app.pr" "$url"; then
      cp "$work/$app.pr.body" "$work/$app.pr.json"
      return 0
    fi
  done
  echo "  no protected-resource metadata for $mcp_url" >&2
  return 1
}

# A file name for a cache keyed by URL.
cache_key() {
  printf '%s' "$1" | tr -c 'A-Za-z0-9' '_'
}

# Authorization-server metadata for an issuer, into the file this prints: RFC
# 8414's URL (path-style when the issuer has a path), then OpenID Connect
# discovery (connect/docs/probing.md step 4). One recording per issuer per run.
authorization_server() {
  local issuer="${1%/}" origin path url cached
  cached="$work/as.$(cache_key "$issuer").json"
  if [[ ! -e "$cached" ]]; then
    origin="$(origin_of "$issuer")"
    path="$(path_of "$issuer")"
    local candidates=("$origin/.well-known/oauth-authorization-server$path")
    [[ -z "$path" ]] || candidates+=("$origin/.well-known/openid-configuration$path")
    candidates+=("$issuer/.well-known/openid-configuration")
    for url in "${candidates[@]}"; do
      if get_json as "$url"; then
        cp "$work/as.body" "$cached"
        break
      fi
    done
  fi
  [[ -e "$cached" ]] || {
    echo "  no authorization-server metadata for $issuer" >&2
    return 1
  }
  printf '%s' "$cached"
}

# The vendor's answer to one refresh with a fake client and token, as
# token_error.json's content, into the file this prints. One recording per
# token endpoint per run.
token_error() {
  local endpoint="$1" cached body
  cached="$work/token.$(cache_key "$endpoint").json"
  if [[ ! -e "$cached" ]]; then
    request token -X POST -H 'accept: application/json' \
      --data-urlencode 'grant_type=refresh_token' \
      --data-urlencode "refresh_token=$fake_refresh_token" \
      --data-urlencode "client_id=$fake_client_id" \
      "$endpoint" || return 1
    # The body as JSON when it is JSON, else as the text it was.
    body="$(jq -c . "$work/token.body" 2>/dev/null || jq -Rs . "$work/token.body")"
    jq -n \
      --arg request "$token_error_request" \
      --argjson status "$(cat "$work/token.status")" \
      --arg content_type "$(header_of token content-type)" \
      --argjson body "$body" \
      '{request: $request, status: $status, content_type: $content_type, body: $body}' \
      >"$cached"
  fi
  printf '%s' "$cached"
}

# Moves both files into place together, so an app is never half re-recorded.
write_observations() {
  local app="$1"
  mkdir -p "$out/$app"
  mv "$work/$app.metadata.json" "$out/$app/metadata.json"
  cp "$2" "$out/$app/token_error.json"
}

calibrate_mcp() {
  local app="$1" mcp_url="$2" challenge issuer metadata errors
  request "$app.init" -X POST \
    -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
    -d "$initialize" "$mcp_url" || return 1
  challenge="$(header_of "$app.init" www-authenticate)"
  protected_resource "$app" "$mcp_url" "$challenge" || return 1
  issuer="$(jq -r '.authorization_servers[0] // empty' "$work/$app.pr.json")"
  [[ -n "$issuer" ]] || {
    echo "  protected-resource metadata names no authorization server" >&2
    return 1
  }
  metadata="$(authorization_server "$issuer")" || return 1
  errors="$(token_error "$(jq -r '.token_endpoint // empty' "$metadata")")" || return 1
  jq -n \
    --arg mcp_url "$mcp_url" \
    --argjson initialize_status "$(cat "$work/$app.init.status")" \
    --arg www_authenticate "$challenge" \
    --slurpfile protected_resource "$work/$app.pr.json" \
    --slurpfile authorization_server "$metadata" \
    '{
      mcp_url: $mcp_url,
      initialize_status: $initialize_status,
      www_authenticate: $www_authenticate,
      protected_resource: $protected_resource[0],
      authorization_server: $authorization_server[0]
    }' >"$work/$app.metadata.json"
  write_observations "$app" "$errors"
}

# An API connector has no MCP server to ask: its vendor's OAuth discovery
# document, and a refused refresh at the token URL the registry names.
calibrate_api() {
  local app="$1" file="$2" authorization_url token_url metadata errors
  authorization_url="$(toml_value "$file" authorization_url)"
  token_url="$(toml_value "$file" token_url)"
  [[ -n "$authorization_url" && -n "$token_url" ]] || {
    echo "  $file has no [api] authorization_url and token_url" >&2
    return 1
  }
  metadata="$(authorization_server "$(origin_of "$authorization_url")")" || return 1
  errors="$(token_error "$token_url")" || return 1
  jq -n \
    --arg note "API connector: $(toml_value "$file" name | sed 's/ .*//') OAuth 2.0 discovery, no MCP server" \
    --slurpfile authorization_server "$metadata" \
    '{mcp_url: null, note: $note, authorization_server: $authorization_server[0]}' \
    >"$work/$app.metadata.json"
  write_observations "$app" "$errors"
}

if [[ ${#apps[@]} -eq 0 ]]; then
  for file in "$registry"/*/app.toml; do
    if [[ "$(toml_value "$file" status)" == live ]]; then
      apps+=("$(basename "$(dirname "$file")")")
    fi
  done
fi

failed=()
first=true
for app in "${apps[@]}"; do
  file="$registry/$app/app.toml"
  if [[ ! -f "$file" || "$(toml_value "$file" status)" != live ]]; then
    echo "$app: not a live app in $registry" >&2
    failed+=("$app")
    continue
  fi
  mcp_url="$(toml_value "$file" mcp_url)"
  if [[ "$mcp_url" == *"{tenant}"* ]]; then
    if [[ -z "${CALIBRATE_TENANT:-}" ]]; then
      echo "$app: its mcp_url is per account; set CALIBRATE_TENANT to a test account's (connect/docs/test-accounts.md)" >&2
      failed+=("$app")
      continue
    fi
    mcp_url="${mcp_url//\{tenant\}/$CALIBRATE_TENANT}"
  fi
  if $dry_run; then
    if [[ "$(toml_value "$file" connector)" == api ]]; then
      echo "$app: would GET OAuth discovery at $(origin_of "$(toml_value "$file" authorization_url)"), then one refused refresh at $(toml_value "$file" token_url)"
    else
      echo "$app: would POST initialize to $mcp_url, then GET its OAuth metadata, then one refused refresh at its token endpoint"
    fi
    continue
  fi
  if ! $first; then
    sleep "$pause_seconds"
  fi
  first=false
  echo "$app"
  if [[ "$(toml_value "$file" connector)" == api ]]; then
    calibrate_api "$app" "$file" || failed+=("$app")
  elif [[ -n "$mcp_url" ]]; then
    calibrate_mcp "$app" "$mcp_url" || failed+=("$app")
  else
    echo "  $file has no mcp_url" >&2
    failed+=("$app")
  fi
done
if $dry_run; then
  exit 0
fi

# What moved, for the person reading: changed files, then any new ones.
if [[ "$out" == "$root"/* ]]; then
  git -C "$root" diff --stat -- "$out"
  git -C "$root" status --short -- "$out" | sed -n 's/^?? /new: /p'
fi

if [[ ${#failed[@]} -gt 0 ]]; then
  echo "not re-recorded (their files are untouched): ${failed[*]}" >&2
  exit 1
fi
