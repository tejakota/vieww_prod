# Releasing vieww

How a version is chosen, cut, checked and shipped (FW-01, FW-03, FW-06).

## Version policy

* One version for the whole workspace (`[workspace.package] version`); every
  public crate (`ci/release/publish-order.txt`) carries it.
* **Pre-1.0:** `0.MINOR.PATCH`. A MINOR bump may break the API; a PATCH never
  does. Pre-releases use `-beta.N` / `-rc.N` (`0.1.0-beta.1`).
* Every release has a `## [x.y.z]` section in `CHANGELOG.md`, written in the
  PR that makes the change (an `[Unreleased]` entry), renamed at release time.
* MSRV (`rust-version`) moves only in a MINOR release and is called out.

## Channels

| Channel | What | Where |
|---|---|---|
| nightly | the last green **4 · Release** run on `main`, mode *gate and build* (started by hand) | Actions artifacts, kept 30 days |
| beta | `v0.x.y-beta.N` tags | GitHub Release marked pre-release; crates.io pre-release |
| stable | `v0.x.y` tags | GitHub Release; crates.io |

## Before the first publish

These need the owner and are done once:

1. **Decide about the HE-AAC tables.** `vieww-audio`'s `sbr_tables.rs` holds
   standard tables transcribed from GPL-2.0 code
   ([the note](../../crates/vieww-audio/tools/THIRD_PARTY.md)). A version on
   crates.io can be yanked and never deleted, so settle this first.
2. Add the `CARGO_REGISTRY_TOKEN` secret, from <https://crates.io/settings/tokens>
   with the *publish-new* and *publish-update* scopes. crates.io limits how fast
   an account may create new crates, and there are 55: **ask help@crates.io for
   a higher limit beforehand**, or the publish stops partway. Running it again
   carries on from there (`ci/release/publish.sh`).
3. Under Settings → Environments, give `release` a required reviewer.
4. Under Settings → Advanced Security, turn on private vulnerability reporting.
   `SECURITY.md` sends people there.

## Cutting a release

Every workflow is started by hand: Actions → the workflow → **Run workflow**.
Nothing runs on a push, a tag or a schedule.

1. Pick the commit: `main`, with **1 · Check** (thorough) green on it.
2. Set the version: edit `[workspace.package] version` and the `version =`
   of every `vieww-*` entry in `[workspace.dependencies]`. In `CHANGELOG.md`,
   move what is under `[Unreleased]` to a dated `## [X.Y.Z]` section. Then:

   ```sh
   python3 -I ci/release/crate-files.py       # each crate's licence and README
   ci/release/publish-check.sh --order        # the publish order
   ci/release/publish-check.sh --verify       # packages and builds every crate
   ```

   Commit: `release: vX.Y.Z`.
3. Rehearse: run **4 · Release** in mode *rehearse* and fix what is red. It
   publishes nothing.
4. Tag and push: `git tag -s vX.Y.Z && git push origin vX.Y.Z`.
5. Run **4 · Release** from the tag ("Use workflow from" → the tag), in mode
   *publish*. It runs the whole gate, builds the installers and waits for your
   approval. Then it publishes the crates and drafts the GitHub Release with
   its checksums, SBOM and build provenance. The tag must equal the version.
6. Run **2 · Devices** on the tag and merge its run folders into the checklist
   (`ci/vieww checklist ... -o CHECKLIST.md`).
7. Read the checklist. Every row PASS or an accepted, written exception →
   publish the draft release.

## Signing

Provenance needs no certificate: `gh attestation verify <file> -R
tejakota/vieww_prod` checks any released file. Platform code signing needs
certificates the owner buys, stored as repository secrets; until they exist,
installers ship unsigned and `MANIFEST.txt` says so on each one.

| Platform | Secrets | Tool |
|---|---|---|
| Windows | `WINDOWS_CERT_PFX` (base64), `WINDOWS_CERT_PASSWORD` | `signtool sign /fd sha256 /tr <rfc3161>` |
| macOS | `APPLE_DEVELOPER_ID_P12`, `APPLE_P12_PASSWORD`, `APPLE_NOTARY_KEY` (API key .p8), `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER` | `codesign --options runtime`, `xcrun notarytool submit --wait`, `stapler staple` |
| Android | `ANDROID_KEYSTORE` (base64), `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` | APK: `apksigner sign`. AAB: `vieww package aab` (the project's `gradlew bundleRelease`, or `cargo apk` + `bundletool build-bundle`) then `sign.sh apk` — jarsigner with the *upload* key; Play App Signing holds the delivery key |

`packaging/sign.sh` applies whichever of these are present and verifies the
result (`signtool verify /pa`, `codesign --verify --strict` +
`spctl --assess`, `apksigner verify`); with none present it is a no-op that
says so.
