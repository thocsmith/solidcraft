#!/usr/bin/env bash
# The repository checks a UI change can break, as `Format and repository checks` in ci.yml runs them.
# All of them run; the failed ones are listed at the end.
cd "$GITHUB_WORKSPACE/src" || exit 1
failed=()
check() {
  echo "::group::$*"
  if "$@"; then echo "::endgroup::"; else echo "::endgroup::"; echo "::error title=Repository check::$* failed"; failed+=("$*"); fi
}
check cargo fmt --all -- --check
for task in assets icons "licences --check" package-includes layers ui-containers ui-modules lists "i18n --check --no-registry" \
  mesh-decisions app-geometry raw-files maths-copies ui-text-ids skills; do
  # shellcheck disable=SC2086
  check cargo xtask $task
done
check cargo test -q -p xtask --locked
check bash scripts/test-format-pending.sh
check bash scripts/test-result-versions-pending.sh
echo "${#failed[@]} failed"
printf '%s\n' "${failed[@]}"
[ ${#failed[@]} -eq 0 ]
