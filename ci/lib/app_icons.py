"""A mobile app's icon and launch screen, for Android and iOS.

    python3 ci/lib/app_icons.py write [APP ...]   write them (default: every app; needs Pillow)
    python3 ci/lib/app_icons.py check FOLDER      fail if a folder's are missing
    python3 ci/lib/app_icons.py apk FILE          fail if an APK carries no icon (needs aapt)
    python3 ci/lib/app_icons.py ipa FILE          fail if an IPA carries no icon

One picture and one colour make all of them: <app>/icon/mark.png, the app's
mark on nothing, and `[icon] ground` in its ci.toml. The mark of an app with a
vieww splash is drawn by the splash itself (`cargo run --example icon`, in
apps/bundle for the apps inside it). `write` turns the two into

    icon/res/              what cargo-apk packs (`resources` in Cargo.toml)
    icon/Assets.xcassets   what ci/kinds/mobile-app/ios.toml compiles

and both are committed, so a build needs neither Pillow nor the example. The
mobile-app kind's builds run `check` before they compile and `apk` or `ipa` on
what they made: an app cannot ship with the system's placeholder unnoticed.
"""
import glob
import json
import os
import plistlib
import re
import shutil
import subprocess
import sys
import tomllib
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# What `check` asks for, under <app>/icon.
FILES = [
    "res/mipmap-anydpi-v26/ic_launcher.xml",
    "res/mipmap-xxxhdpi/ic_launcher.png",
    "res/mipmap-xxxhdpi/ic_launcher_foreground.png",
    "res/values/app.xml",
    "res/values-v31/app.xml",
    "Assets.xcassets/Contents.json",
    "Assets.xcassets/AppIcon.appiconset/Contents.json",
    "Assets.xcassets/AppIcon.appiconset/icon.png",
    "Assets.xcassets/LaunchGround.colorset/Contents.json",
    "Assets.xcassets/LaunchMark.imageset/Contents.json",
    "Assets.xcassets/LaunchMark.imageset/mark.png",
]

# The mark's side, as a share of each picture's. Android masks an adaptive
# icon to any shape inside the middle 72 of its 108 units and promises only a
# circle of 66: a square of 48 has its corners at 68, and marks round theirs.
ADAPTIVE, TILE = 48 / 108, 0.62

INFO = {"author": "ci/lib/app_icons.py", "version": 1}

ADAPTIVE_XML = """<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/ground" />
    <foreground android:drawable="@mipmap/ic_launcher_foreground" />
</adaptive-icon>
"""

# The window is the app's own colour until its first frame.
VALUES_XML = """<?xml version="1.0" encoding="utf-8"?>
<resources>
    <color name="ground">{ground}</color>
    <style name="App" parent="@android:style/Theme.DeviceDefault.NoActionBar">
        <item name="android:windowBackground">@color/ground</item>
    </style>
</resources>
"""

# Android 12 draws a launch screen for every app: the icon, on this.
VALUES_V31_XML = """<?xml version="1.0" encoding="utf-8"?>
<resources>
    <style name="App" parent="@android:style/Theme.DeviceDefault.NoActionBar">
        <item name="android:windowBackground">@color/ground</item>
        <item name="android:windowSplashScreenBackground">@color/ground</item>
    </style>
</resources>
"""


def die(message):
    print(f"::error::{message}")
    sys.exit(1)


def apps():
    """Every project with an [icon] table: name -> (folder, ground)."""
    found = {}
    for path in glob.glob(os.path.join(ROOT, "**", "ci.toml"), recursive=True):
        with open(path, "rb") as fh:
            m = tomllib.load(fh)
        if "icon" in m:
            found[m["name"]] = (os.path.dirname(path), m["icon"]["ground"])
    return found


def put(folder, name, content):
    path = os.path.join(folder, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(content)


def write(folder, ground):
    from PIL import Image, ImageDraw

    if not re.fullmatch(r"#[0-9A-Fa-f]{6}", ground):
        die(f"{folder}: [icon] ground must be #RRGGBB, not {ground!r}")
    rgb = tuple(int(ground[i:i + 2], 16) for i in (1, 3, 5))
    icon = os.path.join(folder, "icon")
    mark = Image.open(os.path.join(icon, "mark.png")).convert("RGBA")
    if mark.width != mark.height or mark.width < 1024:
        die(f"{icon}/mark.png must be square and at least 1024 pixels, not {mark.size}")
    for made in ("res", "Assets.xcassets"):
        shutil.rmtree(os.path.join(icon, made), ignore_errors=True)

    def picture(side, share, base):
        """The mark at `share` of `side`, in the middle of `base`."""
        m = round(side * share)
        at = (side - m) // 2
        out = Image.new("RGBA", (side, side), base)
        out.alpha_composite(mark.resize((m, m), Image.LANCZOS), (at, at))
        return out

    def save(image, name):
        path = os.path.join(icon, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        image.save(path)

    clear, solid = (0, 0, 0, 0), rgb + (255,)
    save(picture(432, ADAPTIVE, clear), "res/mipmap-xxxhdpi/ic_launcher_foreground.png")
    # Before Android 8 nothing masks an icon, so it brings its own corners.
    shape = Image.new("L", (768, 768), 0)
    ImageDraw.Draw(shape).rounded_rectangle((0, 0, 767, 767), 168, fill=255)
    legacy = picture(192, TILE, solid)
    legacy.putalpha(shape.resize((192, 192), Image.LANCZOS))
    save(legacy, "res/mipmap-xxxhdpi/ic_launcher.png")
    put(icon, "res/mipmap-anydpi-v26/ic_launcher.xml", ADAPTIVE_XML)
    put(icon, "res/values/app.xml", VALUES_XML.format(ground=ground))
    put(icon, "res/values-v31/app.xml", VALUES_V31_XML)

    def contents(name, **body):
        put(icon, f"Assets.xcassets/{name}Contents.json", json.dumps({**body, "info": INFO}, indent=2) + "\n")

    contents("")
    # Opaque: the App Store refuses an icon with an alpha channel.
    save(picture(1024, TILE, solid).convert("RGB"), "Assets.xcassets/AppIcon.appiconset/icon.png")
    contents("AppIcon.appiconset/", images=[
        {"filename": "icon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}])
    save(mark.resize((330, 330), Image.LANCZOS), "Assets.xcassets/LaunchMark.imageset/mark.png")
    contents("LaunchMark.imageset/", images=[{"filename": "mark.png", "idiom": "universal", "scale": "3x"}])
    contents("LaunchGround.colorset/", colors=[{"idiom": "universal", "color": {"color-space": "srgb", "components": {
        **{c: f"0x{v:02X}" for c, v in zip(("red", "green", "blue"), rgb)}, "alpha": "1.000"}}}])


def check(folder):
    missing = [f for f in FILES if not os.path.isfile(os.path.join(folder, "icon", f))]
    if missing:
        die(f"{folder} has no app icon (icon/{missing[0]} and {len(missing) - 1} more are missing): "
            "see ci/lib/app_icons.py")
    print(f"{folder}: icon and launch screen present")


def apk(path):
    tools = sorted(glob.glob(os.path.join(os.environ.get("ANDROID_HOME", ""), "build-tools", "*", "aapt")))
    aapt = shutil.which("aapt") or (tools[-1] if tools else die("no aapt: set ANDROID_HOME"))
    badging = subprocess.run([aapt, "dump", "badging", path], capture_output=True, text=True, check=True).stdout
    icons = re.findall(r"^application-icon-(\d+):'([^']+)'", badging, re.M)
    with zipfile.ZipFile(path) as z:
        packed = set(z.namelist())
    if not icons or not all(file in packed for _, file in icons):
        die(f"{path} has no app icon: Cargo.toml needs `resources` and `icon` under [package.metadata.android]")
    print(f"{path}: icon {', '.join(sorted({file for _, file in icons}))}")


def ipa(path):
    with zipfile.ZipFile(path) as z:
        names = z.namelist()
        info = next((n for n in names if re.fullmatch(r"Payload/[^/]+\.app/Info\.plist", n)), None)
        if not info:
            die(f"{path} has no Info.plist")
        plist, app = plistlib.loads(z.read(info)), info[:-len("Info.plist")]
    primary = plist.get("CFBundleIcons", {}).get("CFBundlePrimaryIcon", {})
    files = primary.get("CFBundleIconFiles", [])
    if primary.get("CFBundleIconName") != "AppIcon" or f"{app}Assets.car" not in names or not any(
            n.startswith(app + f) for f in files for n in names):
        die(f"{path} has no app icon")
    if not plist.get("UILaunchScreen", {}).get("UIColorName"):
        die(f"{path}: the launch screen is blank")
    print(f"{path}: icon {', '.join(files)}, launch screen {plist['UILaunchScreen']}")


def main(args):
    command, rest = (args[0], args[1:]) if args else ("", [])
    if command == "write":
        known = apps()
        for name in rest or sorted(known):
            if name not in known:
                die(f"{name}: no project of that name has an [icon] in its ci.toml")
            write(*known[name])
            print(f"{name}: written")
    elif command in ("check", "apk", "ipa") and len(rest) == 1:
        {"check": check, "apk": apk, "ipa": ipa}[command](rest[0])
    else:
        die(__doc__.split("\n\n")[1])


if __name__ == "__main__":
    main(sys.argv[1:])
