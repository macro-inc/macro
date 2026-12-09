"""Tests for checks/proto_check.py using temporary repository trees and fixtures."""

import contextlib
import io
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

CHECKS_DIR = Path(__file__).resolve().parent.parent
REPO_ROOT = CHECKS_DIR.parent
sys.path.insert(0, str(CHECKS_DIR))

import proto_check  # noqa: E402

VALID_PROTO = """syntax = "proto3";

package example_service.v1;

import "google/protobuf/timestamp.proto";

service ExampleControl {
  rpc GetStatus(GetStatusRequest) returns (StatusResponse);
  rpc RefreshStatus(RefreshStatusRequest) returns (StatusResponse);
}

enum HealthState {
  HEALTH_STATE_UNSPECIFIED = 0;
  HEALTH_STATE_READY = 1;
}

message GetStatusRequest {
  string resource_id = 1;
}

message RefreshStatusRequest {
  string resource_id = 1;
}

message StatusResponse {
  HealthState state = 1;
  google.protobuf.Timestamp updated_at = 2;
}
"""

UNFORMATTED_PROTO = """syntax = "proto3";

package example_service.v1;

service ExampleControl {
rpc GetStatus(GetStatusRequest) returns (GetStatusResponse);
}

message GetStatusRequest{
string   resource_id=1;
}

message GetStatusResponse {
  bool ok = 1;
}
"""

LINT_VIOLATING_PROTO = """syntax = "proto3";

package example_service.v1;

service ExampleControl {
  rpc get_status(GetStatusRequest) returns (GetStatusResponse);
}

message GetStatusRequest {
  string resourceId = 1;
}

message GetStatusResponse {
  bool ok = 1;
}
"""

SYNTAX_INVALID_PROTO = """syntax = "proto3";

package example_service.v1;

message Broken {
  string missing_field_number = ;
}
"""

BROKEN_TYPE_REF_PROTO = """syntax = "proto3";

package example_service.v1;

message UsesMissingType {
  DoesNotExist missing = 1;
}
"""

SIBLING_TYPES_PROTO = """syntax = "proto3";

package example_service.v1;

message SharedItem {
  string id = 1;
}
"""

SIBLING_INTERNAL_PROTO = """syntax = "proto3";

package example_service.v1;

import "example_service/v1/types.proto";

service Items {
  rpc GetItem(GetItemRequest) returns (GetItemResponse);
}

message GetItemRequest {
  string id = 1;
}

message GetItemResponse {
  SharedItem item = 1;
}
"""


def requires_buf(test_method):
    """Run real `buf` tests when `buf` is installed; fail if `REQUIRE_BUF=1` and missing."""

    def wrapper(self: "ProtoCheckTests") -> None:
        if shutil.which("buf") is None:
            if os.environ.get("REQUIRE_BUF") == "1":
                self.fail("REQUIRE_BUF=1 is set but 'buf' is not on PATH")
            self.skipTest("buf is not installed on PATH")
        test_method(self)

    wrapper.__name__ = test_method.__name__
    return wrapper


class ProtoCheckTests(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        shutil.copy2(REPO_ROOT / "buf.yaml", self.root / "buf.yaml")

    def write_proto(self, rel_path: str, content: str, *, track: bool = True) -> None:
        path = self.root / rel_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        if track:
            subprocess.run(["git", "-C", str(self.root), "add", rel_path], check=True)

    def run_check(self, argv: list[str] | None = None) -> tuple[int, str, str]:
        stdout = io.StringIO()
        stderr = io.StringIO()
        with (
            contextlib.chdir(self.root),
            contextlib.redirect_stdout(stdout),
            contextlib.redirect_stderr(stderr),
        ):
            code = proto_check.main(argv or [])
        return code, stdout.getvalue(), stderr.getvalue()

    def test_zero_proto_files_passes_cleanly(self) -> None:
        self.assertEqual(self.run_check(), (0, "", ""))

    def test_vendored_whatsapp_protos_are_excluded(self) -> None:
        self.write_proto(
            "crates/comms/whatsapp/whatsmeow_proto/proto/waE2E/WAWebProtobufsE2E.proto",
            SYNTAX_INVALID_PROTO,
        )
        self.write_proto(
            "crates/comms/whatsapp/whatsmeow_signal/proto/wire.proto",
            SYNTAX_INVALID_PROTO,
        )
        self.assertEqual(self.run_check(), (0, "", ""))
        # Relative `..` path traversal into a vendored directory stays excluded.
        self.assertEqual(
            self.run_check(
                ["crates/comms/whatsapp/../whatsapp/whatsmeow_proto/proto/waE2E/WAWebProtobufsE2E.proto"]
            ),
            (0, "", ""),
        )

    def test_nonexistent_cli_path_fails_clearly(self) -> None:
        code, _stdout, stderr = self.run_check(["does/not/exist.proto"])
        self.assertEqual(code, 1)
        self.assertIn("path not found", stderr)

    def test_proto_root_discovery(self) -> None:
        self.assertEqual(
            proto_check.proto_root_for(
                "crates/clients/services/authentication_service_rpc/proto/authentication_service/v1/internal.proto"
            ),
            "crates/clients/services/authentication_service_rpc/proto",
        )
        self.assertEqual(
            proto_check.proto_root_for("services/example_service/proto/example/v1/api.proto"),
            "services/example_service/proto",
        )
        self.assertEqual(
            proto_check.proto_root_for("crates/misplaced/foo.proto"),
            "crates/misplaced",
        )

    def test_missing_buf_fails_clearly_when_proto_files_exist(self) -> None:
        self.write_proto(
            "crates/clients/services/example_rpc/proto/example_service/v1/internal.proto",
            VALID_PROTO,
        )
        with mock.patch.object(proto_check.shutil, "which", return_value=None):
            code, _stdout, stderr = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("buf", stderr)
        self.assertIn("nix develop", stderr)

    @requires_buf
    def test_valid_formatted_proto_passes(self) -> None:
        self.write_proto(
            "crates/clients/services/example_rpc/proto/example_service/v1/internal.proto",
            VALID_PROTO,
        )
        code, stdout, stderr = self.run_check()
        self.assertEqual((code, stdout, stderr), (0, "", ""))

    @requires_buf
    def test_unformatted_proto_fails_with_diff_and_fix_hint_then_formats(self) -> None:
        rel = "crates/clients/services/example_rpc/proto/example_service/v1/internal.proto"
        self.write_proto(rel, UNFORMATTED_PROTO)

        code, stdout, _stderr = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("unformatted .proto files", stdout)
        self.assertIn("just proto-fmt", stdout)
        self.assertIn("@@", stdout)

        fix_code, _fix_out, fix_err = self.run_check(["--fix"])
        self.assertEqual((fix_code, fix_err), (0, ""))

        after_code, after_out, after_err = self.run_check()
        self.assertEqual((after_code, after_out, after_err), (0, "", ""))

    @requires_buf
    def test_lint_violation_fails_cleanly(self) -> None:
        self.write_proto(
            "crates/clients/services/example_rpc/proto/example_service/v1/internal.proto",
            LINT_VIOLATING_PROTO,
        )
        code, stdout, _stderr = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("proto lint failed", stdout)
        self.assertIn("resourceId", stdout)
        self.assertIn("get_status", stdout)

    @requires_buf
    def test_invalid_syntax_and_broken_type_reference_fail_cleanly(self) -> None:
        rel = "crates/clients/services/example_rpc/proto/example_service/v1/internal.proto"
        self.write_proto(rel, SYNTAX_INVALID_PROTO)
        code, stdout, _stderr = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("proto schema validation failed", stdout)

        self.write_proto(rel, BROKEN_TYPE_REF_PROTO)
        code, stdout, _stderr = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("proto schema validation failed", stdout)
        self.assertIn("DoesNotExist", stdout)

    @requires_buf
    def test_cross_file_import_within_proto_root_passes_when_scoped(self) -> None:
        types_rel = "crates/clients/services/example_rpc/proto/example_service/v1/types.proto"
        internal_rel = "crates/clients/services/example_rpc/proto/example_service/v1/internal.proto"
        self.write_proto(types_rel, SIBLING_TYPES_PROTO)
        self.write_proto(internal_rel, SIBLING_INTERNAL_PROTO)

        code, stdout, stderr = self.run_check([internal_rel])
        self.assertEqual((code, stdout, stderr), (0, "", ""))

    @requires_buf
    def test_ancestor_proto_never_checks_or_mutates_vendored_protos(self) -> None:
        vendored_rel = "crates/comms/whatsapp/whatsmeow_proto/proto/waE2E/WAWebProtobufsE2E.proto"
        vendored_signal_rel = "crates/comms/whatsapp/whatsmeow_signal/proto/wire.proto"
        self.write_proto(vendored_rel, UNFORMATTED_PROTO)
        self.write_proto(vendored_signal_rel, SYNTAX_INVALID_PROTO)

        # Stray `.proto` directly in an ancestor of the vendored directories
        # falls back to `crates/comms/whatsapp` as its root.
        stray_rel = "crates/comms/whatsapp/stray.proto"
        self.write_proto(stray_rel, UNFORMATTED_PROTO)

        # `--fix` formats the stray file without touching either vendored proto.
        fix_code, _fix_out, fix_err = self.run_check(["--fix"])
        self.assertEqual((fix_code, fix_err), (0, ""))
        self.assertEqual(
            (self.root / vendored_rel).read_text(encoding="utf-8"),
            UNFORMATTED_PROTO,
        )
        self.assertEqual(
            (self.root / vendored_signal_rel).read_text(encoding="utf-8"),
            SYNTAX_INVALID_PROTO,
        )

        # Check mode never reports errors from the excluded vendored protos
        # (even though `wire.proto` has invalid syntax).
        code, stdout, _stderr = self.run_check()
        self.assertEqual(code, 1)  # stray.proto fails PACKAGE_DIRECTORY_MATCH
        self.assertNotIn("whatsmeow_proto", stdout)
        self.assertNotIn("whatsmeow_signal", stdout)
        self.assertNotIn("proto schema validation failed", stdout)


if __name__ == "__main__":
    unittest.main()
