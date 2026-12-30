#!/usr/bin/env bash
#
# Publish every public crate to crates.io, in ci/release/publish-order.txt's
# order, and carry on where an earlier run stopped.
#
#   CARGO_REGISTRY_TOKEN=... ci/release/publish.sh
#   ci/release/publish.sh --dry-run    # say what would be published, and stop
#
# Not `cargo publish --workspace`: crates.io lets an account create only a few
# new crates at once and then one every several minutes, so a first release of
# this many is refused partway, and that command cannot be run a second time —
# it stops at the first crate that is already there. This one skips a version
# the registry has, and waits and tries again when it is told to slow down.
#
# VIEWW_PUBLISH_MINUTES (default 100) is how long it may keep going; the CI job
# is stopped at 120. Out of time, it says so and exits 75: run it again.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

index="${VIEWW_PUBLISH_INDEX:-https://index.crates.io}"
wait="${VIEWW_PUBLISH_WAIT:-300}"
deadline=$((SECONDS + ${VIEWW_PUBLISH_MINUTES:-100} * 60))
version="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
mapfile -t crates < <(grep -v '^#' ci/release/publish-order.txt)
[[ -n "$version" && ${#crates[@]} -gt 0 ]] || { echo "publish: no version or no crates" >&2; exit 1; }

# 0: the registry has this version. 1: it does not. Anything else that is not a
# clear answer stops the run, rather than being taken for "not published".
published() {
	local name="$1" body status
	body="$(mktemp)"
	# Every crate here is named with four letters or more: `ab/cd/abcd…`.
	status="$(curl -sS --retry 5 -o "$body" -w '%{http_code}' "$index/${name:0:2}/${name:2:2}/$name")"
	case "$status" in
	200) grep -qF "\"vers\":\"$version\"" "$body" && status=0 || status=1 ;;
	404 | 410 | 451) status=1 ;;
	*)
		echo "publish: the index answered $status for $name" >&2
		status=2
		;;
	esac
	rm -f "$body"
	return "$status"
}

todo=()
for name in "${crates[@]}"; do
	rc=0
	published "$name" || rc=$?
	case "$rc" in
	0) echo "publish: $name $version is already there" ;;
	1) todo+=("$name") ;;
	*) exit 1 ;;
	esac
done
echo "publish: ${#todo[@]} of ${#crates[@]} crates to publish at $version"
if [[ "${1:-}" == "--dry-run" ]]; then
	printf '  %s\n' "${todo[@]}"
	exit 0
fi

log="$(mktemp)"
trap 'rm -f "$log"' EXIT
for name in "${todo[@]}"; do
	# `cargo publish` returns once the registry serves the crate, so the next
	# one can depend on it.
	until cargo publish --locked -p "$name" 2>&1 | tee "$log"; do
		if ! grep -qiE '429|too many requests|rate limit|too many crates' "$log"; then
			echo "publish: $name failed; the crates before it are published" >&2
			exit 1
		fi
		if ((SECONDS + wait > deadline)); then
			echo "publish: out of time, waiting on the registry's limit at $name. Run this again to carry on." >&2
			exit 75
		fi
		echo "publish: asked to slow down; trying $name again in ${wait}s"
		sleep "$wait"
	done
done
echo "publish: all ${#crates[@]} crates are at $version"
