#!/usr/bin/env python3
"""Root-token arranging for the Rust provisioner's disposable-OpenBao tests.

Only `test.rs` next to this file runs it. It bootstraps the vault through the
Python operator tools, plants or reads state with the root token, and logs in
as the document storage service. Talks only to a loopback OpenBao
(`OPENBAO_FIXTURE_ADDRESS`, `OPENBAO_FIXTURE_ROOT_TOKEN`).
"""

import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[5] / "infra" / "openbao"))
from openbao_provisioning import (  # noqa: E402
    bootstrap_root, lifecycle_role, provision_team, service_role,
)
from test_provisioner_fixture import ROOT_TOKEN, Key, client  # noqa: E402

ALGORITHMS = ["ES256"]


def key(private_path, public_path=None):
    """A fixture `Key` over existing PEM files instead of fresh ones."""
    existing = Key.__new__(Key)
    existing.path = Path(private_path)
    existing.public = Path(public_path).read_text() if public_path else None
    return existing


def snapshot(root, team):
    """Everything the provisioner may write for a team, as OpenBao reports it."""
    ns = f"team-{team}"
    exists = root.request("GET", f"sys/namespaces/{ns}", missing=True) is not None

    def read(path, namespace=ns):
        if namespace and not exists:
            return None
        return (root.request("GET", path, namespace=namespace, missing=True) or {}).get("data")

    mounts = read("sys/mounts") or {}
    auths = read("sys/auth") or {}
    return {
        "namespace": exists,
        "mounts": {path: (mount["type"], mount["options"]) for path, mount in mounts.items()},
        "auths": {path: mount["type"] for path, mount in auths.items()},
        "kv": read("passwords/config"),
        "jwt": read("auth/macro/config"),
        "policy": read("sys/policies/acl/passwords-service"),
        "role": read("auth/macro/role/passwords-service"),
        "lifecycle": read(f"auth/macro-lifecycle/role/{ns}", None),
    }


def plant(root, team, case, service_public, issuer, other_public):
    """Arrange one team's state as a crash, an operator, or a tamperer left it."""
    ns = f"team-{team}"
    if case == "partial":
        # A crash after the namespace and the first mount.
        root.request("POST", f"sys/namespaces/{ns}", {})
        root.request("POST", "sys/mounts/passwords", {"type": "kv", "options": {"version": "2"}}, ns)
    elif case == "operator":
        # Set up by an operator with the root token.
        provision_team(root, team, [service_public], issuer, ALGORITHMS, overwrite=True)
    elif case == "passwords-mount":
        # An existing namespace without our mounts, already erasable.
        root.request("POST", f"auth/macro-lifecycle/role/{ns}", lifecycle_role(team))
        root.request("POST", f"sys/namespaces/{ns}", {})
        root.request("POST", "sys/mounts/passwords", {"type": "kv", "options": {"version": "1"}}, ns)
    elif case == "jwt-config":
        root.request("POST", "auth/macro/config", {
            "jwt_validation_pubkeys": [other_public], "bound_issuer": issuer, "jwt_supported_algs": ALGORITHMS,
        }, ns)
    elif case == "service-policy":
        root.request("PUT", "sys/policies/acl/passwords-service", {"policy": 'path "*" { capabilities = ["read"] }'}, ns)
    elif case == "service-role":
        root.request("POST", "auth/macro/role/passwords-service",
                     {**service_role(team), "bound_audiences": ["someone-else"]}, ns)
    else:
        raise ValueError(f"unknown case {case}")


def service_login(root, team, service_key, issuer):
    """Log in as the document storage service would; returns its token."""
    login = root.request("POST", "auth/macro/login", {
        "role": "passwords-service",
        "jwt": service_key.jwt({"iss": issuer, "sub": "macro-passwords-service",
                                "aud": "macro-passwords", "team_id": str(team)}),
    }, f"team-{team}")
    if login["auth"]["policies"] != ["passwords-service"]:
        raise ValueError("service login got unexpected policies")
    return login["auth"]["client_token"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("bootstrap", "snapshot", "namespaces", "plant", "service"))
    parser.add_argument("--team")
    parser.add_argument("--case")
    parser.add_argument("--issuer")
    parser.add_argument("--service-key")
    parser.add_argument("--service-public")
    parser.add_argument("--other-public")
    parser.add_argument("--provisioner-public")
    parser.add_argument("--provisioner-issuer")
    arguments = parser.parse_args()
    root = client(ROOT_TOKEN)
    read = lambda path: Path(path).read_text() if path else None  # noqa: E731

    if arguments.command == "bootstrap":
        bootstrap_root(root, [read(arguments.service_public)], arguments.issuer, ALGORITHMS,
                       read(arguments.provisioner_public), arguments.provisioner_issuer)
    elif arguments.command == "snapshot":
        print(json.dumps(snapshot(root, arguments.team), sort_keys=True))
    elif arguments.command == "namespaces":
        print(json.dumps(root.request("LIST", "sys/namespaces")["data"]["keys"]))
    elif arguments.command == "plant":
        plant(root, arguments.team, arguments.case, read(arguments.service_public), arguments.issuer,
              read(arguments.other_public))
    elif arguments.command == "service":
        # Proves the setup works end to end: log in as the service, write a
        # value with check-and-set, and read it back.
        ns = f"team-{arguments.team}"
        service = client(service_login(root, arguments.team, key(arguments.service_key), arguments.issuer))
        service.request("POST", "passwords/data/item", {"options": {"cas": 0}, "data": {"password": "synthetic"}}, ns)
        current = service.request("GET", "passwords/data/item", namespace=ns)["data"]
        if current["data"]["password"] != "synthetic":
            raise ValueError("service read back a different value")


if __name__ == "__main__":
    main()
