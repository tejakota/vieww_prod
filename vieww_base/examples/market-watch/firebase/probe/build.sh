#!/usr/bin/env bash
# The probe APK:  firebase/probe/build.sh OUT.apk
#
# With a pinned Gradle, because the Android plugin breaks on newer ones and a
# CI image moves its own. The wrapper is made in an empty folder, so the
# image's Gradle never reads this project.
set -euo pipefail
out="$(realpath -m "${1:?usage: build.sh OUT.apk}")"
here="$(cd "$(dirname "$0")" && pwd)"
export JAVA_HOME="${JAVA_HOME_17_X64:-${JAVA_HOME:-}}"
work="$(mktemp -d)"
touch "$work/settings.gradle"
gradle -q --no-daemon -p "$work" wrapper --gradle-version 8.14.3
"$work/gradlew" -q --no-daemon -p "$here" assembleDebug
cp "$here/build/outputs/apk/debug/probe-debug.apk" "$out"
ls -l "$out"
