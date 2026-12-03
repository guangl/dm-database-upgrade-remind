"""Verify the shipped DuckDB snapshot and the maintainer's rebuild workflow."""

import csv
import contextlib
import io
import os
import hashlib
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

import duckdb

from catalogs import manage


CATALOGS = Path(__file__).resolve().parents[1] / "catalogs"
LOW = "8.1.4.80"
HIGH = "8.1.4.116"
OLD_LOW = "V8.1.4.80-Build(2025.07.28-285229)ENT Pack24"
OLD_HIGH = "V8.1.4.116-Build(2025.09.09-292243)ENT Pack6"


class CatalogTest(unittest.TestCase):
    def test_missing_schema_logs_the_native_error(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(manage, "ROOT", Path(tmp)), \
                patch.dict(os.environ, XDG_STATE_HOME=tmp), patch.object(sys, "argv", ["manage.py", "check"]):
            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr), self.assertRaises(SystemExit) as stopped:
                manage.main()
            self.assertEqual(stopped.exception.code, 1)
            message, path = stderr.getvalue().strip().split("\n错误日志：")
            self.assertIn("[DMR-IO-006]", message)
            self.assertIn(message, Path(path).read_text(encoding="utf-8"))

    def test_shipped_comparison(self):
        with duckdb.connect(str(CATALOGS / "versions.duckdb"), read_only=True) as db:
            query = "FROM compare_versions(?, ?)"
            counts = dict(
                db.execute(
                    "SELECT change_kind, count(*) " + query + " GROUP BY change_kind",
                    [LOW, HIGH],
                ).fetchall()
            )
            self.assertEqual(counts, {"仅低": 3, "仅高": 19, "已变": 2, "待核实": 42})
            changed = (
                "SELECT parameter_name, low_default_value, high_default_value "
                + query
                + " WHERE change_kind = '已变' ORDER BY 1"
            )
            self.assertEqual(
                db.execute(changed, [LOW, HIGH]).fetchall(),
                [("CAST_DIGIT_MODE", "1", "0"), ("CHAR_CHECK_INTEGRATED", "0", "1")],
            )
            self.assertEqual(
                db.execute(changed, [HIGH, LOW]).fetchall()[0],
                ("CAST_DIGIT_MODE", "0", "1"),
            )
            for aliases in ([OLD_LOW, OLD_HIGH], [OLD_LOW.replace("Pack24", "Pack1"), HIGH],
                            ["v08.01.04.080", OLD_HIGH.split()[0]]):
                self.assertEqual(db.execute(changed, aliases).fetchall(),
                                 db.execute(changed, [LOW, HIGH]).fetchall())
            for versions in (
                [LOW, OLD_LOW],
                [LOW, HIGH + "-invalid"],
                [LOW, "unknown-build"],
                ["unknown-build", HIGH],
                [LOW, LOW],
            ):
                with self.subTest(versions=versions), self.assertRaises(duckdb.Error):
                    db.execute("SELECT * " + query, versions).fetchall()

    def test_reject_invalid_sources(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            snapshot = root / "build.csv"
            manifest = root / "versions.csv"
            fields = manage.VERSION_FIELDS
            for invalid in (
                "header",
                "width",
                "no_versions",
                "blank_field",
                "duplicate_version",
                "invalid_baseline",
                "unsafe_path",
                "invalid_digest",
                "missing_snapshot",
                "wrong_digest",
                "no_parameters",
                "invalid_parameter",
                "duplicate_parameter",
            ):
                with self.subTest(invalid=invalid), patch.object(manage, "ROOT", root):
                    data = {
                        "no_parameters": b"NAME,DEFAULT_VALUE\n",
                        "invalid_parameter": b"NAME,DEFAULT_VALUE\nlowercase,1\n",
                        "duplicate_parameter": b"NAME,DEFAULT_VALUE\nP,1\nP,2\n",
                    }.get(invalid, b"NAME,DEFAULT_VALUE\nP,1\n")
                    snapshot.write_bytes(data)
                    row = [
                        "8.1.4.99",
                        "id",
                        "platform",
                        "source",
                        "pkg.zip",
                        "0" * 64,
                        "build.csv",
                        hashlib.sha256(data).hexdigest(),
                    ]
                    if invalid == "invalid_baseline":
                        row[0] = "8.1.4.099"
                    if invalid == "unsafe_path":
                        row[6] = "../build.csv"
                    if invalid == "invalid_digest":
                        row[5] = "short"
                    if invalid == "missing_snapshot":
                        snapshot.unlink()
                    if invalid == "wrong_digest":
                        row[7] = "0" * 64
                    if invalid == "blank_field":
                        row[2] = ""
                    with manifest.open("w", newline="", encoding="utf-8") as f:
                        writer = csv.writer(f)
                        writer.writerow(fields if invalid != "header" else ["bad"])
                        if invalid != "no_versions":
                            writer.writerow(row if invalid != "width" else row[:-1])
                        if invalid == "duplicate_version":
                            writer.writerow(row)
                    with self.assertRaises(ValueError):
                        manage.load_sources()

    def test_add_version_then_detect_drift_and_preserve_valid_database(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "catalogs"
            shutil.copytree(CATALOGS, root)

            def run(mode):
                with (
                    patch.object(manage, "ROOT", root),
                    patch.object(manage, "DATABASE", root / "versions.duckdb"),
                    patch.object(sys, "argv", ["manage.py", mode]),
                ):
                    with (
                        contextlib.redirect_stderr(io.StringIO()),
                        contextlib.redirect_stdout(io.StringIO()),
                    ):
                        try:
                            manage.main()
                        except SystemExit as error:
                            return error.code
                        return 0

            source = root / "fixture.csv"
            source.write_bytes(
                b"NAME,DEFAULT_VALUE\nCAST_DIGIT_MODE,0007\nTEST_ONLY,\n"
            )
            sha = hashlib.sha256(source.read_bytes()).hexdigest()
            manifest = root / "versions.csv"
            with manifest.open(newline="", encoding="utf-8") as f:
                template = next(csv.DictReader(f))
            template.update(
                version="8.1.4.99",
                build_id="test-build-id",
                snapshot=source.name,
                snapshot_sha256=sha,
            )
            with manifest.open("a", newline="", encoding="utf-8") as f:
                csv.DictWriter(f, fieldnames=template.keys()).writerow(template)

            self.assertNotEqual(run("check"), 0)
            for mode in ("rebuild", "check"):
                result = run(mode)
                self.assertEqual(result, 0)
            db_file = root / "versions.duckdb"
            with duckdb.connect(str(db_file)) as db:
                rows = db.execute(
                    "SELECT parameter_name, default_value FROM parameter_defaults WHERE version = '8.1.4.99' ORDER BY 1"
                ).fetchall()
                self.assertEqual(
                    rows, [("CAST_DIGIT_MODE", "0007"), ("TEST_ONLY", None)]
                )
                db.execute(
                    "UPDATE parameter_defaults SET default_value = 'drift' WHERE version = '8.1.4.99' AND parameter_name = 'CAST_DIGIT_MODE'"
                )
            self.assertNotEqual(run("check"), 0)

            original = db_file.read_bytes()
            source.write_bytes(source.read_bytes() + b"TEST_ONLY,2\n")
            manifest.write_text(
                manifest.read_text(encoding="utf-8").replace(
                    sha, hashlib.sha256(source.read_bytes()).hexdigest()
                ),
                encoding="utf-8",
            )
            self.assertNotEqual(run("rebuild"), 0)
            self.assertEqual(original, db_file.read_bytes())


if __name__ == "__main__":
    unittest.main()
