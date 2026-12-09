#!/usr/bin/env python3
"""Provision local Passwords teams without deleting or replacing secret data."""

import argparse
import json
import os
from pathlib import Path
import sys
from urllib.parse import urlsplit
from urllib.request import ProxyHandler, build_opener
from uuid import UUID

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "openbao"))
from openbao_provisioning import JWT_ALGORITHMS, NoRedirect, OpenBaoClient, bootstrap_root, provision_team  # noqa: E402


class LocalOpenBao(OpenBaoClient):
    def __init__(self, address, token, audit_id=None):
        parsed = urlsplit(address)
        if (
            parsed.scheme != "http"
            or parsed.hostname not in ("127.0.0.1", "localhost", "::1", "openbao")
            or parsed.username
            or parsed.password
            or parsed.path not in ("", "/")
            or parsed.query
            or parsed.fragment
        ):
            raise ValueError("bootstrap accepts only an explicit local OpenBao HTTP origin")
        super().__init__(address, token, build_opener(ProxyHandler({}), NoRedirect()), audit_id)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--address", required=True)
    parser.add_argument("--init-file", type=Path, help="local bootstrap.json copied from the instance volume")
    parser.add_argument("--team-id", required=True, type=UUID, action="append", help="repeat for each team")
    parser.add_argument("--jwt-public-key", required=True, type=Path, action="append",
                        help="PEM public key to trust; repeat to trust the old and new key during a switch")
    parser.add_argument("--jwt-alg", required=True, action="append", choices=JWT_ALGORITHMS,
                        help="JWT algorithm to accept; repeat for both during a switch")
    parser.add_argument("--jwt-issuer", required=True)
    parser.add_argument("--provisioner-public-key", type=Path,
                        help="the scoped provisioner's PEM public key; without it no provisioner identity is set up")
    parser.add_argument("--provisioner-issuer", help="the scoped provisioner's JWT issuer")
    parser.add_argument("--provisioner-alg", action="append", choices=JWT_ALGORITHMS,
                        help="JWT algorithm the scoped provisioner signs with (ES256 for the KMS key)")
    arguments = parser.parse_args()
    token = os.environ.get("BAO_TOKEN")
    if arguments.init_file:
        if token:
            parser.error("use --init-file or BAO_TOKEN, not both")
        token = json.loads(arguments.init_file.read_text())["root_token"]
    if not token:
        parser.error("--init-file or BAO_TOKEN is required (local bootstrap identity only)")
    client = LocalOpenBao(arguments.address, token)
    public_keys = [path.read_text() for path in arguments.jwt_public_key]
    provisioner_key = arguments.provisioner_public_key and arguments.provisioner_public_key.read_text()
    if not bootstrap_root(client, public_keys, arguments.jwt_issuer, arguments.jwt_alg, provisioner_key,
                          arguments.provisioner_issuer, arguments.provisioner_alg):
        print("No --provisioner-public-key: skipped the scoped provisioner identity")
    for team_id in arguments.team_id:
        result = provision_team(client, team_id, public_keys, arguments.jwt_issuer, arguments.jwt_alg, overwrite=True)
        print(f"Provisioned local Passwords namespace {result.namespace}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, RuntimeError, OSError) as error:
        print(str(error), file=sys.stderr)
        sys.exit(1)
