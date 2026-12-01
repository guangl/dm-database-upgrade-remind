#!/bin/sh
# Run from the repository root with a built executable as the first argument.
set -eu
tool=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
trial=$(mktemp -d)
trap 'rm -rf "$trial"' 0
export DAMENG_CLI_HOME="$trial/manager"
cp config.example.toml "$trial/review config.toml"
cd "$trial"

low='V8.1.4.80-Build(2025.07.28-285229)ENT Pack24'
build='V8.1.4.120-Build(2026.01.01-123)ENT Pack2'
printf '%s\n' 'NAME,DEFAULT_VALUE' 'CAST_DIGIT_MODE,7' > ./-defaults.csv
"$tool" import "$build" < ./-defaults.csv > receipt
grep -F "$build" receipt > /dev/null
"$tool" import -- "$build" -defaults.csv > duplicate
grep -F '相同清单' duplicate > /dev/null

# CLI operands override config. Keep report, logs and errors on separate streams.
printf '%s\n' 'NAME,PARA_VALUE' 'CAST_DIGIT_MODE,3' |
    "$tool" compare -c 'review config.toml' "$low" "$build" -i - -o - --log-level info \
    > 'review output.md' 2> diagnostics
grep -Fx '| CAST_DIGIT_MODE | 1 | 7 | 3 | 运行值与目标默认值不同，缺少文件值 |' 'review output.md' > /dev/null
grep -F '| CAST_DIGIT_MODE | 3 | 1 | 7 |' 'review output.md' > /dev/null
grep -F 'INFO' diagnostics > /dev/null
"$tool" compare --config='review config.toml' -o default.md </dev/null
grep -F '| CAST_DIGIT_MODE | 1 | 0 |' default.md > /dev/null

for expected in 1 2; do
    case "$expected" in
        1) set -- import "$build" missing.csv ;;
        2) set -- compare --bad-option ;;
    esac
    if "$tool" "$@" > result 2> diagnostics; then exit 1; else code=$?; fi
    test "$code" -eq "$expected"
    test ! -s result
    test -s diagnostics
done
