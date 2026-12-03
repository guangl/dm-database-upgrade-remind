"""Run after cargo build --locked --bin dm-database-upgrade-remind. No database driver required."""

import csv
import importlib.util
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch


TOOL = Path(sys.argv.pop(1)).resolve() if __name__ == "__main__" else None
SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "collect_defaults.py"
spec = importlib.util.spec_from_file_location("collect_defaults", SCRIPT)
collector = importlib.util.module_from_spec(spec)
spec.loader.exec_module(collector)
# An actual V$INSTANCE result from a DM 8.1.3.140 Pack5 server.
SERVER = ("DM Database Server x64 V8", "1-3-140-2024.05.27-229704-20093-ENT")
BUILD = "8.1.3.140"


class CollectorTests(unittest.TestCase):
    def test_redirected_help_is_utf8_with_a_western_code_page(self):
        result = subprocess.run([sys.executable, SCRIPT, "--help"], capture_output=True,
                                env=dict(os.environ, PYTHONIOENCODING="cp1252"), check=True)
        self.assertIn("实例运行值", result.stdout.decode("utf-8"))

    def test_system_error_keeps_native_cause_and_writes_the_same_diagnosis(self):
        import errno
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, XDG_STATE_HOME=folder):
            failure = OSError(errno.ENOSPC, "disk full")
            message, path = collector.failure_message("采集失败", failure).strip().split("\n错误日志：")
            self.assertIn("[DMR-IO-002]", message)
            self.assertIn(str(failure), message)
            self.assertIn(message, Path(path).read_text(encoding="utf-8"))
            with patch.dict(os.environ, XDG_STATE_HOME=path):
                fallback = collector.failure_message("采集失败", failure)
                self.assertIn(message, fallback)
                self.assertIn("无法保存错误日志", fallback)

    def test_baseline_uses_only_four_version_components(self):
        for build in (SERVER[1], "1-3-140", "01-03-0140-another-build"):
            self.assertEqual(collector.server_build(SERVER[0], build), BUILD)
        for server, build in ((None, SERVER[1]), ("unknown", SERVER[1]),
                              (SERVER[0], None), (SERVER[0], "1-3-140x"),
                              (SERVER[0], "1-3-4294967296")):
            with self.assertRaises(ValueError):
                collector.server_build(server, build)

    @unittest.skipUnless(TOOL, "requires CLI path")
    def test_cli_round_trip(self):
        rows = [("CAST_DIGIT_MODE", ""), ("TEST_NULL", None), ("STR", ' 一,二"三\r\n四 ')]
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder) / "defaults.dmbundle"
            cursor = Mock()
            cursor.fetchall.side_effect = [[SERVER], rows]
            cursor.fetchone.return_value = (3, 3, 1)
            driver = Mock(PG_UTF8=1)
            driver.connect.return_value.cursor.return_value = cursor
            with patch.dict(sys.modules, dmPython=driver), patch.object(sys, "argv", [
                    str(SCRIPT), "--user", "reader", "--host", "db", "--port", "5400", "--dminit", "/unused/path", "-o", str(target)
            ]), patch.object(collector.getpass, "getpass", return_value="fixture"), patch("sys.stdout", new_callable=io.StringIO):
                collector.main()
            driver.connect.assert_called_once_with(user="reader", server="db", port=5400, local_code=1, password="fixture")
            self.assertEqual([call.args[0] for call in cursor.execute.call_args_list], [
                "SELECT SVR_VERSION, BUILD_VERSION FROM V$INSTANCE",
                "SELECT COUNT(*), COUNT(DISTINCT PARA_NAME), COUNT(*) - COUNT(DEFAULT_VALUE) FROM V$DM_INI",
                "SELECT PARA_NAME, DEFAULT_VALUE FROM V$DM_INI ORDER BY PARA_NAME",
            ])
            env = dict(os.environ, DM_PLUGIN_DATA_DIR=folder, DM_PLUGIN_CONFIG_DIR=folder)
            args = [TOOL, "import", "--bundle"]
            subprocess.run(args + [target], cwd=folder, env=env, capture_output=True, check=True)
            duplicate = subprocess.run(args + ["-"], cwd=folder, env=env, input=target.read_bytes(),
                                       capture_output=True, check=True)
            self.assertIn("已有相同清单", duplicate.stdout.decode())
            with next((Path(folder) / "defaults").glob("*.csv")).open(encoding="utf-8", newline="") as f:
                stored = {row["NAME"]: (row["DEFAULT_VALUE"], row["IS_NULL"]) for row in csv.DictReader(f)}
            self.assertEqual(stored, {name: (value or "", str(int(value is None))) for name, value in rows})

            previous = target.read_bytes()
            for bad_rows in ([("A", "0")], [("A", ""), ("A", ""), ("C", None)],
                             [("A", 5), ("B", ""), ("C", None)]):
                cursor.fetchall.side_effect = [[SERVER], bad_rows]
                with self.assertRaises(ValueError):
                    collector.collect(cursor, target)
                self.assertEqual(target.read_bytes(), previous)

    @unittest.skipUnless(TOOL, "requires CLI path")
    def test_instance_bundle_offline_review(self):
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder) / "prod.dmbundle"
            cursor = Mock()
            rows = [("CAST_DIGIT_MODE", "0", "0"), ("TEST_STR", ' 文,字"', None)]
            cursor.fetchall.side_effect = [[SERVER], rows]
            cursor.fetchone.return_value = (2, 2)
            collector.collect(cursor, target, instance=True)
            self.assertEqual([call.args[0] for call in cursor.execute.call_args_list], [
                "SELECT SVR_VERSION, BUILD_VERSION FROM V$INSTANCE",
                "SELECT COUNT(*), COUNT(DISTINCT PARA_NAME) FROM V$DM_INI",
                "SELECT PARA_NAME, PARA_VALUE, FILE_VALUE FROM V$DM_INI ORDER BY PARA_NAME",
            ])
            original = target.read_bytes()
            env = dict(os.environ, DM_PLUGIN_DATA_DIR=folder, DM_PLUGIN_CONFIG_DIR=folder)
            report = subprocess.run([TOOL, "compare", "--from", "-", "--to", "8.1.4.116"],
                                    cwd=folder, env=env, input=original, capture_output=True, check=True)
            text = report.stdout.decode()
            self.assertIn(BUILD, text)
            self.assertEqual(original.decode().splitlines()[1], BUILD)
            self.assertIn("源构建缺少默认参数清单", text)
            self.assertIn("运行值、文件值均与目标默认值一致", text)
            self.assertIn("缺少文件值，目标清单无此项", text)
            cursor.fetchall.side_effect = [[SERVER], rows[:1]]
            with self.assertRaises(ValueError):
                collector.collect(cursor, target, instance=True)
            self.assertEqual(target.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
