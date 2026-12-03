"""Rebuild or verify the offline DuckDB catalog from its checked-in CSV sources."""

import argparse
import csv
import hashlib
import io
import os
from pathlib import Path
import re
import tempfile
import sys

import duckdb

if __package__:
    from scripts.collect_defaults import failure_message
else:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
    from collect_defaults import failure_message


ROOT = Path(__file__).resolve().parent
DATABASE = ROOT / "versions.duckdb"
VERSION_FIELDS = (
    "version",
    "build_id",
    "platform",
    "source",
    "package",
    "package_sha256",
    "snapshot",
    "snapshot_sha256",
)


def read_csv(data, name, fields):
    reader = csv.reader(io.StringIO(data.decode("utf-8-sig"), newline=""), strict=True)
    if next(reader, None) != list(fields):
        raise ValueError(f"{name}: expected columns {', '.join(fields)}")
    for row in reader:
        if len(row) != len(fields):
            raise ValueError(f"{name}:{reader.line_num}: expected {len(fields)} fields")
        yield tuple(row)


def load_sources():
    manifest = ROOT / "versions.csv"
    versions = list(read_csv(manifest.read_bytes(), manifest.name, VERSION_FIELDS))
    if not versions:
        raise ValueError("versions.csv: empty catalog")
    names = set()
    snapshots = set()
    defaults = []
    for row in versions:
        metadata = dict(zip(VERSION_FIELDS, row))
        version, snapshot = metadata["version"], metadata["snapshot"]
        if any(
            not value
            or value.strip() != value
            or re.search(r"[\x00-\x1f\x7f-\x9f]", value)
            for value in row
        ):
            raise ValueError(f"{version}: invalid version metadata")
        if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){3}", version) or any(
            int(part) > 0xFFFFFFFF for part in version.split(".")
        ):
            raise ValueError(f"{version}: expected a canonical four-part baseline version")
        if version in names or snapshot.lower() in snapshots:
            raise ValueError(f"{version}: duplicate version or snapshot {snapshot}")
        names.add(version)
        snapshots.add(snapshot.lower())
        for field in ("snapshot_sha256", "package_sha256"):
            if not re.fullmatch("[0-9a-fA-F]{64}", metadata[field]):
                raise ValueError(f"{version}: invalid {field}")
        if (
            not re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]*\.csv", snapshot)
            or snapshot.lower() == manifest.name
        ):
            raise ValueError(f"{version}: invalid snapshot filename {snapshot}")
        path = ROOT / snapshot
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"{snapshot}: expected a regular file")
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != metadata["snapshot_sha256"].lower():
            raise ValueError(f"{snapshot}: SHA-256 mismatch")
        parameters = set()
        for name, value in read_csv(data, snapshot, ("NAME", "DEFAULT_VALUE")):
            if not re.fullmatch("[A-Z0-9_]+", name) or name in parameters:
                raise ValueError(
                    f"{snapshot}: invalid or duplicate parameter name {name!r}"
                )
            parameters.add(name)
            defaults.append((version, name, value if value != "" else None))
        if not parameters:
            raise ValueError(f"{snapshot}: empty parameter snapshot")
    return sorted(versions), sorted(defaults)


def schema_signature(connection):
    tables = connection.execute("""
        SELECT table_name, sql FROM duckdb_tables()
        WHERE schema_name = 'main' AND NOT internal ORDER BY table_name
    """).fetchall()
    macros = connection.execute("""
        SELECT function_name, parameters, macro_definition FROM duckdb_functions()
        WHERE schema_name = 'main' AND NOT internal AND function_type IN ('macro', 'table_macro')
        ORDER BY function_name
    """).fetchall()
    return tables, macros


def check(path, schema, versions, defaults):
    with (
        duckdb.connect(":memory:") as reference,
        duckdb.connect(str(path), read_only=True) as db,
    ):
        reference.execute(schema)
        if schema_signature(db) != schema_signature(reference):
            raise ValueError(f"{path.name}: schema differs from schema.sql")
        for table, order, expected in (
            ("versions", "version", versions),
            ("parameter_defaults", "version, parameter_name", defaults),
        ):
            actual = db.execute(f"SELECT * FROM {table} ORDER BY {order}").fetchall()
            if actual != expected:
                raise ValueError(
                    f"{path.name}: {table} differs from the source CSV records"
                )


def rebuild(path, schema, versions, defaults):
    # A fresh database on the same filesystem keeps validation failures away
    # from the previous snapshot and permits an atomic rename at the end.
    with tempfile.TemporaryDirectory(dir=path.parent) as directory:
        temporary = Path(directory) / path.name
        with duckdb.connect(
            str(temporary), config={"storage_compatibility_version": "v1.4.0"}
        ) as db:
            db.execute("BEGIN TRANSACTION")
            db.execute(schema)
            db.executemany(
                "INSERT INTO versions VALUES (?, ?, ?, ?, ?, ?, ?, ?)", versions
            )
            db.executemany("INSERT INTO parameter_defaults VALUES (?, ?, ?)", defaults)
            db.execute("COMMIT")
            db.execute("CHECKPOINT")
        check(temporary, schema, versions, defaults)
        if Path(f"{path}.wal").exists():
            raise ValueError(
                f"{path.name}: existing WAL must be checkpointed before replacement"
            )
        os.replace(temporary, path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("rebuild", "check"))
    args = parser.parse_args()
    try:
        schema = (ROOT / "schema.sql").read_text(encoding="utf-8")
        versions, defaults = load_sources()
        action = rebuild if args.command == "rebuild" else check
        action(DATABASE, schema, versions, defaults)
    except OSError as exc:
        parser.exit(1, failure_message(f"catalog {args.command} failed", exc))
    except (ValueError, csv.Error, duckdb.Error) as exc:
        parser.exit(1, f"catalog {args.command} failed: {exc}\n")
    print(
        f"{args.command} OK: {len(versions)} versions, {len(defaults)} parameter defaults"
    )


if __name__ == "__main__":
    main()
