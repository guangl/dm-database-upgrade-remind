#!/usr/bin/env python3
"""Export a versioned Dameng defaults catalog or source instance snapshot."""

import argparse
from contextlib import closing
import csv
import datetime
import getpass
import os
from pathlib import Path
import re
import sys
import tempfile


def describe_os_error(error):
    # Windows Python may expose a Win32 error or only a C runtime errno.
    winerror = getattr(error, "winerror", None)
    if winerror is not None:
        column, number = "win32", winerror
    elif sys.platform == "darwin":
        column, number = "macos", error.errno
    elif sys.platform == "win32":
        # Resolve CRT names symbolically. Their numbers can differ from Linux.
        import errno
        crt_codes = {"ENOENT": 2, "EIO": 5, "EACCES": 13, "EPERM": 1,
                     "ENOSPC": 28, "EROFS": 30, "EEXIST": 17, "ENOTDIR": 20,
                     "EISDIR": 21, "EMFILE": 24, "EFBIG": 27, "EPIPE": 32}
        column, number = "linux", crt_codes.get(errno.errorcode.get(error.errno))
    elif sys.platform.startswith("linux"):
        column, number = "linux", error.errno
    else:
        column, number = "linux", None
    try:
        with Path(__file__).with_name("io-errors.tsv").open(encoding="utf-8") as source:
            for row in csv.DictReader(source, delimiter="\t"):
                if str(number) in row[column].split(","):
                    return f"[{row['code']}] {row['description']}。{row['action']} 原因：{error}"
    except (OSError, UnicodeError, KeyError, csv.Error):
        pass  # A copied standalone collector still reports the original error.
    return f"[DMR-IO-999] 系统操作失败。请保留原始错误号排查。原因：{error}"


def failure_message(operation, error):
    reason = describe_os_error(error) if isinstance(error, OSError) else str(error)
    message = f"{operation}：{reason}"
    try:
        root = Path(os.environ.get("XDG_STATE_HOME", ""))
        if not root.is_absolute():
            root = Path.home() / ".local" / "state"
        directory = root / "dm-database-upgrade-remind" / "logs"
        directory.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", prefix="error-",
                                         suffix=".log", dir=directory, delete=False) as log:
            stamp = datetime.datetime.now(datetime.timezone.utc).isoformat()
            line = "".join(ch if ch.isprintable() else ascii(ch)[1:-1] for ch in message)
            log.write(f"{stamp} ERROR {line}\n")
        return f"{message}\n错误日志：{log.name}\n"
    except (OSError, RuntimeError) as log_error:
        return f"{message}\n无法保存错误日志：{log_error}\n"


def server_build(server_version, build_version):
    """Read the baseline version from V$INSTANCE, independent of packaging metadata."""
    major = re.search(r"\bV([0-9]+)\b", server_version or "", re.I)
    build = re.match(r"([0-9]+)-([0-9]+)-([0-9]+)(?:-|$)", (build_version or "").strip())
    if not (major and build):
        raise ValueError(f"无法识别 V$INSTANCE 基线版本：{server_version!r}, {build_version!r}")
    parts = [int(part) for part in (major[1], *build.groups())]
    if any(part > 0xFFFFFFFF for part in parts):
        raise ValueError(f"基线版本号分段超出范围：{parts}")
    return ".".join(map(str, parts))


def collect(cursor, destination, *, instance=False):
    cursor.execute("SELECT SVR_VERSION, BUILD_VERSION FROM V$INSTANCE")
    versions = cursor.fetchall()
    if len(versions) != 1:
        raise ValueError("V$INSTANCE 必须返回一条实例记录")
    version = server_build(*versions[0])
    if instance:
        cursor.execute("SELECT COUNT(*), COUNT(DISTINCT PARA_NAME) FROM V$DM_INI")
        counts = tuple(cursor.fetchone())
        cursor.execute("SELECT PARA_NAME, PARA_VALUE, FILE_VALUE FROM V$DM_INI ORDER BY PARA_NAME")
        columns = ("NAME", "PARA_VALUE", "FILE_VALUE")
    else:
        cursor.execute("SELECT COUNT(*), COUNT(DISTINCT PARA_NAME), COUNT(*) - COUNT(DEFAULT_VALUE) FROM V$DM_INI")
        counts = tuple(cursor.fetchone())
        cursor.execute("SELECT PARA_NAME, DEFAULT_VALUE FROM V$DM_INI ORDER BY PARA_NAME")
        columns = ("NAME", "DEFAULT_VALUE", "IS_NULL")
    rows = cursor.fetchall()
    actual = (len(rows), len({row[0] for row in rows}))
    if not instance:
        actual += (sum(value is None for name, value in rows),)
    if not rows or counts != actual or actual[0] != actual[1]:
        raise ValueError(f"参数记录与源库统计不符或存在重复名称：源库 {counts}，读出 {actual}")
    temp_path = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", newline="", delete=False,
                                         dir=destination.parent) as output:
            temp_path = Path(output.name)
            if instance:
                output.write(f"DM-UPGRADE-INSTANCE 1\n{version}\n{len(rows)}\n")
            else:
                output.write(f"DM-UPGRADE-DEFAULTS 1\n{version}\n{','.join(map(str, actual))}\n")
            writer = csv.writer(output)
            writer.writerow(columns)
            for name, *values in rows:
                if not isinstance(name, str) or not re.fullmatch(r"[A-Z0-9_]+", name):
                    raise ValueError(f"无效的参数名 {name!r}")
                if any(value is not None and not isinstance(value, str) for value in values):
                    raise ValueError(f"{name} 的值并非字符串或 SQL NULL")
                if instance:
                    writer.writerow((name, *values))
                else:
                    writer.writerow((name, values[0], int(values[0] is None)))
        os.replace(temp_path, destination)
    finally:
        if temp_path is not None and temp_path.exists():
            temp_path.unlink()
    return version, len(rows)


def main():
    parser = argparse.ArgumentParser(description="只读采集达梦版本默认参数，或用 --instance 采集源构建号、实例运行值与文件值")
    parser.add_argument("--instance", action="store_true", help="采集实例运行值与文件值，供 compare、diff 和 verify 使用")
    parser.add_argument("--host", default="localhost", help="数据库主机，默认 localhost")
    parser.add_argument("--port", type=int, default=5236, help="数据库端口，默认 5236")
    parser.add_argument("--user", required=True, help="有权查询 V$INSTANCE 和 V$DM_INI 的用户名")
    parser.add_argument("--dminit", help=argparse.SUPPRESS)
    parser.add_argument("-o", "--output", type=Path, help="采集文件路径")
    args = parser.parse_args()
    destination = args.output or Path("instance.dmbundle" if args.instance else "defaults.dmbundle")
    try:
        import dmPython
    except ImportError as error:
        parser.exit(1, failure_message("请先安装可用的达梦 dmPython 驱动", error))
    try:
        with closing(dmPython.connect(server=args.host, port=args.port, user=args.user,
                                      local_code=dmPython.PG_UTF8, password=getpass.getpass("数据库密码："))) as conn:
            with closing(conn.cursor()) as cursor:
                version, count = collect(cursor, destination, instance=args.instance)
    except (dmPython.Error, OSError, ValueError, EOFError) as error:
        parser.exit(1, failure_message("采集失败", error))
    kind = "实例参数" if args.instance else "默认参数"
    print(f"已采集 {version}，{count} 项{kind}：{destination}")


if __name__ == "__main__":
    # Windows pipes may default to a code page that cannot encode the Chinese help.
    for stream in (sys.stdout, sys.stderr):
        if not stream.isatty():
            stream.reconfigure(encoding="utf-8")
    main()
