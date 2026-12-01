#!/usr/bin/env python3
"""Normalize the pinned root/team mounted OpenBao 2.7.2 API for progenitor.

Raw documents are preserved verbatim. Only operations used by the client survive.
Missing envelope/response definitions are patched here, never in HTTP wrappers.
"""
import copy
import json
from pathlib import Path

# source, path, method, unique operation ID
KEPT_OPERATIONS = (
    ("team", "/auth/macro/login", "post", "login_team"),
    ("root", "/auth/macro-lifecycle/login", "post", "login_lifecycle"),
    ("team", "/passwords/data/{path}", "get", "read_secret"),
    ("team", "/passwords/data/{path}", "post", "write_secret"),
    ("team", "/passwords/metadata/{path}", "get", "read_metadata"),
    ("team", "/passwords/destroy/{path}", "post", "destroy_versions"),
    ("team", "/totp/keys/{name}", "post", "write_totp"),
    ("team", "/totp/keys/{name}", "delete", "delete_totp"),
    ("team", "/totp/code/{name}", "get", "read_totp"),
    ("root", "/sys/namespaces/{path}", "get", "read_namespace"),
    ("root", "/sys/namespaces/{path}", "delete", "delete_namespace"),
    # Team vault provisioning: the provisioner's root identity, then the pieces
    # of one team namespace it creates (team operations carry X-Vault-Namespace).
    ("root", "/auth/macro-provisioner/login", "post", "login_provisioner"),
    ("root", "/sys/namespaces/{path}", "post", "create_namespace"),
    ("root", "/sys/audit", "get", "read_audit_devices"),
    ("root", "/auth/macro-lifecycle/config", "get", "read_lifecycle_config"),
    ("root", "/auth/macro-lifecycle/role/{name}", "get", "read_lifecycle_role"),
    ("root", "/auth/macro-lifecycle/role/{name}", "post", "write_lifecycle_role"),
    ("team", "/sys/mounts", "get", "list_mounts"),
    ("team", "/sys/mounts/{path}", "post", "enable_mount"),
    ("team", "/passwords/config", "get", "read_kv_config"),
    ("team", "/passwords/config", "post", "write_kv_config"),
    ("team", "/sys/auth", "get", "list_auth"),
    ("team", "/sys/auth/{path}", "post", "enable_auth"),
    ("team", "/auth/macro/config", "get", "read_jwt_config"),
    ("team", "/auth/macro/config", "post", "write_jwt_config"),
    ("team", "/sys/policies/acl/{name}", "get", "read_acl_policy"),
    ("team", "/sys/policies/acl/{name}", "post", "write_acl_policy"),
    ("team", "/auth/macro/role/{name}", "get", "read_jwt_role"),
    ("team", "/auth/macro/role/{name}", "post", "write_jwt_role"),
)
LOGINS = ("login_team", "login_lifecycle", "login_provisioner")


def ref(name):
    return {"$ref": f"#/components/schemas/{name}"}


def obj(properties, required=()):
    return {"type": "object", "properties": properties, "required": list(required)}


def array(items):
    return {"type": "array", "items": items}


STRING = {"type": "string"}
INTEGER = {"type": "integer", "format": "uint64", "minimum": 0}
BOOLEAN = {"type": "boolean"}
TIMESTAMP = {"type": "string", "format": "date-time"}
SIGNED = {"type": "integer", "format": "int64"}
# Request numbers are strings: OpenBao 2.7.2 `allowed_parameters` never matches
# a JSON number, so the provisioner policy pins their string forms.
NUMBER_TEXT = STRING
STRINGS = array(STRING)
STRING_MAP = {"type": "object", "additionalProperties": STRING}
JSON_MAP = {"type": "object", "additionalProperties": {}}


def nullable(schema):
    return {**schema, "nullable": True}


def envelope(name):
    return obj({"data": ref(name)}, ("data",))


def response(schema):
    return {"description": "OpenBao response", "content": {"application/json": {"schema": schema}}}


def body(schema):
    return {"required": True, "content": {"application/json": {"schema": schema}}}


def header(name, required):
    return {"in": "header", "name": name, "required": required, "schema": STRING}


def patch(documents):
    # Source definitions describe plugin fields, not the outer OpenBao envelope.
    # Keep the actual payload generic: applications choose their own KV schema.
    schemas = {
        "SecretString": STRING,
        "SecretData": {"type": "object", "additionalProperties": {}},
        "ErrorResponse": obj({"errors": {**array(ref("SecretString")), "default": []}}),
        "LoginRequest": obj({"jwt": ref("SecretString"), "role": STRING}, ("jwt", "role")),
        # lease_duration (seconds) bounds how long callers may reuse the token.
        "LoginAuth": obj({"client_token": ref("SecretString"), "lease_duration": INTEGER}, ("client_token", "lease_duration")),
        "LoginResponse": obj({"auth": ref("LoginAuth")}, ("auth",)),
        "CasOptions": obj({"cas": INTEGER}, ("cas",)),
        "WriteSecretRequest": obj({"data": ref("SecretData"), "options": ref("CasOptions")}, ("data", "options")),
        "KvVersion": obj({"created_time": TIMESTAMP, "deletion_time": STRING, "destroyed": BOOLEAN, "version": INTEGER}, ("created_time", "deletion_time", "destroyed")),
        "KvReadData": obj({"data": ref("SecretData"), "metadata": ref("KvVersion")}, ("data", "metadata")),
        "KvReadResponse": envelope("KvReadData"),
        "KvWriteData": obj({"version": INTEGER, "created_time": TIMESTAMP}, ("version", "created_time")),
        "KvWriteResponse": envelope("KvWriteData"),
        "KvMetadata": obj({"current_version": INTEGER, "versions": {"type": "object", "additionalProperties": ref("KvVersion")}}, ("current_version", "versions")),
        "KvMetadataResponse": envelope("KvMetadata"),
        "DestroyRequest": obj({"versions": array(INTEGER)}, ("versions",)),
        # Import-only TOTP: no generated/exported secret or QR response.
        "TotpWriteRequest": obj({"key": ref("SecretString"), "period": INTEGER, "digits": INTEGER, "algorithm": STRING}, ("key", "period", "digits", "algorithm")),
        "TotpCode": obj({"code": ref("SecretString")}, ("code",)),
        "TotpResponse": envelope("TotpCode"),
        "NamespaceInfo": obj({key: copy.deepcopy(value) for key, value in documents["root"]["components"]["schemas"]["NamespacesReadNamespacesPathResponse"]["properties"].items() if key in ("id", "path", "tainted", "locked")}, ("id", "path", "tainted")),
        "NamespaceResponse": envelope("NamespaceInfo"),
        "EmptyRequest": obj({}),
        # Plugin-generated reads answer every field; absent or null ones stay optional.
        "AuditDevice": obj({"type": STRING, "options": nullable(STRING_MAP)}, ("type",)),
        "AuditDevices": {"type": "object", "additionalProperties": ref("AuditDevice")},
        "AuditDevicesResponse": envelope("AuditDevices"),
        "Mount": obj({"type": STRING, "options": nullable(STRING_MAP)}, ("type",)),
        "Mounts": {"type": "object", "additionalProperties": ref("Mount")},
        "MountsResponse": envelope("Mounts"),
        "EnableMountRequest": obj({"type": STRING, "options": STRING_MAP}, ("type", "options")),
        "EnableAuthRequest": obj({"type": STRING}, ("type",)),
        "KvConfig": obj({"max_versions": INTEGER, "cas_required": BOOLEAN}, ("max_versions", "cas_required")),
        "KvConfigResponse": envelope("KvConfig"),
        "KvConfigRequest": obj({"max_versions": NUMBER_TEXT, "cas_required": BOOLEAN}, ("max_versions", "cas_required")),
        "JwtConfig": obj({
            "jwt_validation_pubkeys": nullable(STRINGS), "bound_issuer": nullable(STRING),
            "jwt_supported_algs": nullable(STRINGS), "oidc_discovery_url": nullable(STRING),
            "jwks_url": nullable(STRING), "provider_config": nullable(JSON_MAP),
        }),
        "JwtConfigResponse": envelope("JwtConfig"),
        "JwtConfigRequest": obj({"jwt_validation_pubkeys": STRINGS, "bound_issuer": STRING, "jwt_supported_algs": STRINGS},
                                ("jwt_validation_pubkeys", "bound_issuer", "jwt_supported_algs")),
        "AclPolicy": obj({"policy": STRING}, ("policy",)),
        "AclPolicyResponse": envelope("AclPolicy"),
        "AclPolicyRequest": obj({"policy": STRING}, ("policy",)),
        "JwtRole": obj({
            "role_type": nullable(STRING), "user_claim": nullable(STRING), "bound_subject": nullable(STRING),
            "bound_audiences": nullable(STRINGS), "bound_claims": nullable(JSON_MAP), "claim_mappings": nullable(JSON_MAP),
            "clock_skew_leeway": nullable(SIGNED), "expiration_leeway": nullable(SIGNED), "not_before_leeway": nullable(SIGNED),
            "token_policies": nullable(STRINGS), "token_no_default_policy": nullable(BOOLEAN),
            "token_ttl": nullable(INTEGER), "token_max_ttl": nullable(INTEGER), "token_explicit_max_ttl": nullable(INTEGER),
            "token_period": nullable(INTEGER), "token_num_uses": nullable(INTEGER), "token_bound_cidrs": nullable(STRINGS),
        }),
        "JwtRoleResponse": envelope("JwtRole"),
        "JwtRoleRequest": obj({
            "role_type": STRING, "user_claim": STRING, "bound_subject": STRING, "bound_audiences": STRINGS,
            "bound_claims": STRING_MAP, "claim_mappings": STRING_MAP,
            "clock_skew_leeway": NUMBER_TEXT, "expiration_leeway": NUMBER_TEXT, "not_before_leeway": NUMBER_TEXT,
            "token_policies": STRINGS, "token_no_default_policy": BOOLEAN,
            "token_ttl": NUMBER_TEXT, "token_max_ttl": NUMBER_TEXT, "token_explicit_max_ttl": NUMBER_TEXT,
        }, ("role_type", "user_claim", "bound_subject", "bound_audiences", "bound_claims", "claim_mappings",
            "clock_skew_leeway", "expiration_leeway", "not_before_leeway", "token_policies",
            "token_no_default_policy", "token_ttl", "token_max_ttl", "token_explicit_max_ttl")),
    }
    success = {
        "login_team": "LoginResponse", "login_lifecycle": "LoginResponse",
        "read_secret": "KvReadResponse", "write_secret": "KvWriteResponse",
        "read_metadata": "KvMetadataResponse", "read_totp": "TotpResponse",
        "read_namespace": "NamespaceResponse", "login_provisioner": "LoginResponse",
        "read_audit_devices": "AuditDevicesResponse", "read_lifecycle_config": "JwtConfigResponse",
        "read_lifecycle_role": "JwtRoleResponse", "list_mounts": "MountsResponse",
        "read_kv_config": "KvConfigResponse", "list_auth": "MountsResponse",
        "read_jwt_config": "JwtConfigResponse", "read_acl_policy": "AclPolicyResponse",
        "read_jwt_role": "JwtRoleResponse",
    }
    requests = {
        "login_team": "LoginRequest", "login_lifecycle": "LoginRequest", "login_provisioner": "LoginRequest",
        "write_secret": "WriteSecretRequest", "destroy_versions": "DestroyRequest", "write_totp": "TotpWriteRequest",
        "create_namespace": "EmptyRequest", "write_lifecycle_role": "JwtRoleRequest",
        "enable_mount": "EnableMountRequest", "write_kv_config": "KvConfigRequest", "enable_auth": "EnableAuthRequest",
        "write_jwt_config": "JwtConfigRequest", "write_acl_policy": "AclPolicyRequest", "write_jwt_role": "JwtRoleRequest",
    }
    paths = {}
    for source, path, method, operation_id in KEPT_OPERATIONS:
        source_path = documents[source]["paths"][path]
        operation = copy.deepcopy(source_path[method])  # Fail closed on source drift.
        operation["operationId"] = operation_id
        parameters = copy.deepcopy(source_path.get("parameters", []))
        # Metadata list/scan are deliberately not exposed by this client.
        parameters.extend([header("X-Vault-Token", operation_id not in LOGINS), header("x-macro-audit-id", False)])
        if source == "team":
            parameters.append(header("X-Vault-Namespace", True))
        if operation_id == "read_secret":
            parameters.append({"in": "query", "name": "version", "required": False, "schema": INTEGER})
        operation["parameters"] = parameters
        if operation_id in requests:
            operation["requestBody"] = body(ref(requests[operation_id]))
        if operation_id in success:
            responses = {"200": response(ref(success[operation_id]))}
        else:
            # Delete namespace may return 200 with a status envelope or empty 204.
            # The acknowledgement is GET 404, so neither response body is needed.
            responses = {"204": {"description": "Operation accepted"}}
            if operation_id == "delete_namespace":
                responses["200"] = {"description": "Asynchronous deletion accepted"}
            if operation_id == "create_namespace":
                # A POST is create-or-update: both answer 200 with the namespace,
                # which callers re-read, so the body is not needed.
                responses = {"200": {"description": "Namespace created or updated"}}
        for code in ("4XX", "5XX"):
            responses[code] = response(ref("ErrorResponse"))
        operation["responses"] = responses
        paths.setdefault("/v1" + path, {})[method] = operation
    return {"openapi": "3.0.3", "info": {"title": "Mounted OpenBao API", "version": "2.7.2"}, "paths": paths, "components": {"schemas": schemas}}


def main():
    here = Path(__file__).resolve().parent
    documents = {name: json.loads((here / f"openbao-2.7.2-{name}.json").read_bytes()) for name in ("root", "team")}
    (here / "openapi.json").write_text(json.dumps(patch(documents), indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
