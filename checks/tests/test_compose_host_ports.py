"""compose_host_ports fails on the mistakes it guards against, in a throwaway tree."""

import contextlib
import io
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import compose_host_ports  # noqa: E402

ALLOWED = """\
services:
  lab:
    ports:
      - "127.0.0.1:${LAB_PORT:-19456}:4566"
      - "127.0.0.1::31993"
      - 9200:9200 # REST API
      - "8080"
  queue:
    ports: ["127.0.0.1:16924:9324"]
    environment:
      ADVERTISED: PLAINTEXT://127.0.0.1:40000
  long:
    ports:
      - target: 80
        published: 8080
  env:
    environment:
      published: "40001"
"""


class ComposeHostPorts(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "docker/lab").mkdir(parents=True)
        (self.root / "docker/lab/compose.yaml").write_text(ALLOWED)

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = compose_host_ports.main()
        return code, out.getvalue()

    def write(self, name: str, text: str) -> None:
        (self.root / name).write_text(text)

    def test_ports_below_the_ephemeral_range_pass(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_defaulted_host_port_in_the_range_fails(self) -> None:
        self.write("docker-compose.yml", 'services:\n  kms:\n    ports:\n      - "127.0.0.1:${KMS_PORT:-35456}:4566"\n')
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("docker-compose.yml:4: host port 35456", out)

    def test_a_flow_list_and_an_unindented_list_fail(self) -> None:
        self.write("a.compose.yml", 'services:\n  sqs:\n    ports: ["127.0.0.1:37924:9324"]\n')
        self.write("compose.override.yaml", "services:\n  k:\n    ports:\n    - 37992:9092/tcp\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("a.compose.yml:3: host port 37924", out)
        self.assertIn("compose.override.yaml:4: host port 37992", out)

    def test_a_long_syntax_published_port_in_the_range_fails(self) -> None:
        self.write("compose.yml", "services:\n  web:\n    ports:\n      - target: 80\n        published: 45000\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("compose.yml:5: host port 45000", out)

    def test_other_spellings_of_a_port_in_the_range_fail(self) -> None:
        self.write(
            "compose.yaml",
            "services:\n"
            "  a:\n    ports: # HTTP\n      - 40001:80\n"
            '  b:\n    "ports": ["40002:80"]\n'
            '  c:\n    ports: [\n      "40003:80",\n    ]\n'
            '  d:\n    ports: [{target: 80, published: "40004"}]\n'
            "  e:\n    ports:\n      - ${HOST_PORT-40005}:80\n      - 40006:${TARGET_PORT}\n"
            "  f:\n    ports:\n      - 32000-61000:80\n",
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        for line, port in [(4, "40001"), (6, "40002"), (10, "40003"), (12, "40004"), (15, "40005"), (16, "40006")]:
            self.assertIn(f"compose.yaml:{line}: host port {port} ", out)
        self.assertIn("compose.yaml:19: host port range 32000-61000 ", out)

    def test_files_that_are_not_compose_files_are_ignored(self) -> None:
        self.write("values.yaml", "ports:\n  - 40000:80\n")
        self.assertEqual(self.run_check(), (0, ""))


if __name__ == "__main__":
    unittest.main()
