#!/usr/bin/env bash
#
# A Flutter project holding the comparison's Market Watch.
#
#   compare/flutter/create.sh DEST      (DEST must not exist yet)
#
# `flutter create` makes the project, so its Gradle, manifest and release
# settings are the ones every new Flutter app of that version ships with. Ours
# go on top: lib/, test/, pubspec.yaml, the analyzer settings, the activity, and one intent filter so
# Firebase Test Lab can launch it.

set -euo pipefail
dest="${1:?usage: create.sh DEST}"
here="$(cd "$(dirname "$0")" && pwd)"
[ ! -e "$dest" ] || { echo "create.sh: $dest already exists" >&2; exit 1; }

flutter create --empty --platforms android --android-language kotlin \
    --org dev.compare --project-name marketwatch_flutter "$dest"
cp -R "$here/lib" "$here/test" "$here/pubspec.yaml" "$here/analysis_options.yaml" "$dest/"
cp "$here/android/MainActivity.kt" \
    "$dest/android/app/src/main/kotlin/dev/compare/marketwatch_flutter/MainActivity.kt"

python3 - "$dest/android/app/src/main/AndroidManifest.xml" <<'PY'
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text()
end = "        </activity>"
assert text.count(end) == 1, "flutter create's manifest has changed shape"
text = text.replace(end, """            <!-- Firebase Test Lab's Game Loop launch (firebase/README.md). -->
            <intent-filter>
                <action android:name="com.google.intent.action.TEST_LOOP"/>
                <category android:name="android.intent.category.DEFAULT"/>
                <data android:mimeType="application/javascript"/>
            </intent-filter>
""" + end)
path.write_text(text)
PY
(cd "$dest" && flutter pub get)
echo "market watch (Flutter) at $dest"
