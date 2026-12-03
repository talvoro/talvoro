#!/usr/bin/env bash
# Unit test for docs-only-filter.sh over file-list fixtures. Run: bash .github/scripts/docs-only-filter.test.sh
set -euo pipefail

filter="$(dirname "$0")/docs-only-filter.sh"
failures=0

# expect <name> <expected output> <file list>
expect() {
  local name="$1" expected="$2" files="$3" actual
  actual="$(printf '%s' "$files" | bash "$filter")"
  if [ "$actual" = "$expected" ]; then
    echo "ok   - $name"
  else
    echo "FAIL - $name: expected code=$expected, got code=$actual"
    failures=$((failures + 1))
  fi
}

expect "docs only" false $'docs/specs/ats-001.md\ndocs/adr/0003-tenancy.md\n'
expect "docs, non-Markdown file" false $'docs/design/logo.svg\n'
expect "root Markdown only" false $'README.md\nGLOSSARY.md\nFEATURE_MAP.md\n'
expect "docs and root Markdown" false $'docs/specs/ats-002.md\nCLAUDE.md\n'
expect "compiled notice Markdown under crates/" true $'crates/ats-core/src/country_packs/br/notices/privacy.md\n'
expect "nested Markdown outside docs/" true $'frontend/README.md\n'
expect "workflow change" true $'.github/workflows/ci.yml\n'
expect "CODEOWNERS change" true $'.github/CODEOWNERS\n'
expect "filter script change" true $'.github/scripts/docs-only-filter.sh\n'
expect "mixed docs and code" true $'docs/specs/ats-001.md\ncrates/ats-api/src/main.rs\n'
expect "mixed root Markdown and lockfile" true $'README.md\nCargo.lock\n'
expect "root non-Markdown file" true $'deny.toml\n'
expect "upper-case extension" true $'README.MD\n'
expect "directory named like docs" true $'docsite/index.md\n'
expect "quoted unusual path" true $'"docs/caf\\303\\251.md"\n'
expect "empty list fails closed" true ''
expect "blank lines only fail closed" true $'\n\n'

if [ "$failures" -ne 0 ]; then
  echo "$failures fixture(s) failed"
  exit 1
fi
echo "all fixtures passed"
