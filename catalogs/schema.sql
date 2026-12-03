CREATE TABLE versions (
    version VARCHAR PRIMARY KEY,
    build_id VARCHAR NOT NULL,
    platform VARCHAR NOT NULL,
    source VARCHAR NOT NULL,
    package VARCHAR NOT NULL,
    package_sha256 VARCHAR NOT NULL,
    snapshot VARCHAR NOT NULL UNIQUE,
    snapshot_sha256 VARCHAR NOT NULL
);

CREATE TABLE parameter_defaults (
    version VARCHAR REFERENCES versions(version),
    parameter_name VARCHAR NOT NULL,
    default_value VARCHAR,
    PRIMARY KEY (version, parameter_name)
);

-- Accept the former full build strings in saved comparisons. The table keys
-- and all new SQL examples use the four-part baseline version.
CREATE MACRO baseline_version(raw_version) AS
    regexp_replace(
        regexp_extract(trim(raw_version),
            '^v?([0-9]+(\.[0-9]+){3})(-build\([0-9]{4}\.[0-9]{2}\.[0-9]{2}-[0-9]+\)[a-z]+( +pack[0-9]+)?)?$', 1, 'i'),
        '(^|\.)0+([0-9])', '\1\2', 'g');

CREATE MACRO compare_versions(lo, hi) AS TABLE
WITH low_rows AS (
    SELECT parameter_name, default_value FROM parameter_defaults WHERE version = baseline_version(lo)
), high_rows AS (
    SELECT parameter_name, default_value FROM parameter_defaults WHERE version = baseline_version(hi)
), differences AS (
    SELECT coalesce(l.parameter_name, h.parameter_name) AS parameter_name,
           l.default_value AS low_default_value,
           h.default_value AS high_default_value,
           CASE
               WHEN l.parameter_name IS NULL THEN '仅高'
               WHEN h.parameter_name IS NULL THEN '仅低'
               WHEN l.default_value IS NULL OR h.default_value IS NULL THEN '待核实'
               ELSE '已变'
           END AS change_kind
    FROM low_rows l FULL JOIN high_rows h USING (parameter_name)
    WHERE l.default_value IS NULL OR h.default_value IS NULL
       OR l.default_value <> h.default_value
)
SELECT * FROM differences
UNION ALL
SELECT error('未知低版本：' || coalesce(lo, 'NULL')), NULL, NULL, NULL
WHERE NOT EXISTS (SELECT 1 FROM versions WHERE version = baseline_version(lo))
UNION ALL
SELECT error('未知高版本：' || coalesce(hi, 'NULL')), NULL, NULL, NULL
WHERE NOT EXISTS (SELECT 1 FROM versions WHERE version = baseline_version(hi))
UNION ALL
SELECT error('低版本和高版本的版本号相同'), NULL, NULL, NULL
WHERE baseline_version(lo) = baseline_version(hi)
ORDER BY parameter_name;
