"""The CI machinery: expressions, the step runner, the planner.

    python3 -m unittest discover -s ci/tests -v
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "ci", "lib"))
import expr  # noqa: E402


class Expressions(unittest.TestCase):
    ctx = {"matrix": {"os": "windows", "hosted": True, "mode": "cpu", "export_only": False, "id": "w"},
           "inputs": {"scope": "gate", "only": "", "publish": False, "legs": "a,b"},
           "env": {"SCOPE": "gate"}, "github": {"event_name": "workflow_dispatch", "ref": "refs/tags/v1.2.0"},
           "steps": {"plan": {"outputs": {"x": "1"}}}, "__status__": "success"}

    def ev(self, text):
        return expr.evaluate(text, self.ctx)

    def test_operators_return_operands(self):
        self.assertEqual(self.ev("matrix.hosted && '1' || ''"), "1")
        self.assertEqual(self.ev("inputs.publish && 'yes' || 'no'"), "no")
        self.assertEqual(self.ev("github.event_name == 'push' && 'gate' || inputs.scope"), "gate")

    def test_loose_equality(self):
        self.assertTrue(self.ev("matrix.os == 'WINDOWS'"))
        self.assertTrue(self.ev("'1' == 1"))
        self.assertFalse(self.ev("inputs.publish == 'false'"))  # boolean vs string, as on GitHub
        self.assertTrue(self.ev("!matrix.export_only"))

    def test_functions(self):
        self.assertTrue(self.ev("startsWith(github.ref, 'refs/tags/v')"))
        self.assertTrue(self.ev("contains(format(',{0},', inputs.legs), ',b,')"))
        self.assertEqual(self.ev("format('{0}-{{x}}', matrix.id)"), "w-{x}")
        self.assertEqual(self.ev("fromJSON('[1,2]')[1]"), 2)
        self.assertEqual(self.ev("steps.plan.outputs.x"), "1")
        self.assertIsNone(self.ev("steps.nope.outputs.x"))

    def test_conditions_imply_success(self):
        failed = dict(self.ctx, __status__="failure")
        self.assertFalse(expr.condition("matrix.hosted", failed))
        self.assertTrue(expr.condition("always() && matrix.hosted", failed))
        self.assertTrue(expr.condition("failure()", failed))
        self.assertTrue(expr.condition(None, self.ctx))

    def test_interpolate(self):
        self.assertEqual(expr.interpolate("screens-${{ matrix.id }}/${{ inputs.publish }}", self.ctx), "screens-w/false")


JOB = r"""
name = "test job"
[defaults]
shell = "bash"
[env]
A = "${{ inputs.who }}"
[[step]]
id = "one"
name = "writes output and env"
run = '''
echo "x=42" >> "$GITHUB_OUTPUT"
echo "B=from-env" >> "$GITHUB_ENV"
echo "$A" > out.txt
'''
[[step]]
name = "reads them"
env = { X = "${{ steps.one.outputs.x }}" }
run = '''
echo "$X $B ${{ matrix.n }}" >> out.txt
'''
[[step]]
name = "skipped"
if = "inputs.who == 'nobody'"
run = "echo skipped >> out.txt"
[[step]]
name = "fails softly"
continue-on-error = true
run = "exit 3"
[[step]]
name = "fails"
run = "exit 4"
[[step]]
name = "not after a failure"
run = "echo nope >> out.txt"
[[step]]
name = "always"
if = "always()"
run = "echo always ${{ job.status }} >> out.txt"
[[step]]
name = "final part"
part = "final"
if = "failure()"
run = "echo final >> out.txt"
"""


class Runner(unittest.TestCase):
    def test_steps_like_github(self):
        with tempfile.TemporaryDirectory() as d:
            job = os.path.join(d, "job.toml")
            with open(job, "w") as f:
                f.write(JOB)
            env = dict(os.environ, GITHUB_WORKSPACE=d, RUNNER_TEMP=d, CI_INPUTS=json.dumps({"who": "me"}),
                       CI_MATRIX=json.dumps({"n": 7}), CI_STEP_TABLE="0", GITHUB_ENV=os.path.join(d, "env"))
            env.pop("GITHUB_STEP_SUMMARY", None)
            r = subprocess.run([sys.executable, os.path.join(ROOT, "ci/lib/run.py"), job], env=dict(env, CI_PART="main"),
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
            r2 = subprocess.run([sys.executable, os.path.join(ROOT, "ci/lib/run.py"), job], env=dict(env, CI_PART="final"),
                                capture_output=True, text=True)
            self.assertEqual(r2.returncode, 1)
            with open(os.path.join(d, "out.txt")) as f:
                got = f.read()
            self.assertEqual(got.split("\n"),
                             ["me", "42 from-env 7", "always failure", "final", ""])
            with open(os.path.join(d, "env")) as f:
                self.assertIn("B<<", f.read())


def plan(workflow, form, ref="refs/heads/main"):
    r = subprocess.run([sys.executable, os.path.join(ROOT, "ci/projects"), "plan", workflow, "--dry"],
                       env=dict(os.environ, FORM=json.dumps(form), GITHUB_REF=ref, GITHUB_STEP_SUMMARY=os.devnull), capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


class Planner(unittest.TestCase):
    def test_check_passes(self):
        r = subprocess.run([sys.executable, os.path.join(ROOT, "ci/projects"), "check"], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_quick_check(self):
        rc, out = plan("check", {"project": "All projects", "depth": "quick", "run_on": "GitHub's machines"})
        self.assertEqual(rc, 0, out)
        self.assertIn("vieww · framework-gate", out)
        self.assertNotIn("framework-coverage", out)  # thorough only
        self.assertNotIn("self-hosted", out)

    def test_machine_check(self):
        rc, out = plan("check", {"project": "wright", "depth": "quick", "run_on": "My Linux machine"})
        self.assertEqual(rc, 0, out)
        self.assertIn("wright · machine", out)
        self.assertNotIn("sandbox-quick", out)

    def test_build_platforms(self):
        rc, out = plan("build", {"project": "wright", "linux": False, "windows": True, "macos": False,
                                 "android": False, "ios": False, "web": False})
        self.assertEqual(rc, 0, out)
        self.assertIn("installers (windows-x64)", out)
        self.assertNotIn("linux-x64", out)

    def test_devices(self):
        rc, out = plan("devices", {"linux": False, "windows": True, "mac": False, "suite": "wright docker suite (Linux)",
                                   "usb_phone": False, "farm": "off"})
        self.assertNotEqual(rc, 0)  # Windows has no docker suite, nothing else picked
        rc, out = plan("devices", {"linux": True, "windows": False, "mac": False, "suite": "everything",
                                   "usb_phone": False, "farm": "Android", "farm_low": True})
        self.assertEqual(rc, 0, out)
        self.assertIn("vieww · farm-phones", out)
        self.assertNotIn("farm-iphones", out)
        rc, out = plan("devices", {"linux": True, "farm": "off"}, ref="refs/heads/topic")
        self.assertNotEqual(rc, 0)
        self.assertIn("main only", out)

    def test_wright_on_real_hardware(self):
        base = {"linux": False, "windows": True, "mac": True, "usb_phone": False, "farm": "off"}
        rc, out = plan("devices", dict(base, suite="wright on real hardware"))
        self.assertEqual(rc, 0, out)
        self.assertIn("wright · hardware-perf-windows", out)
        self.assertIn("wright · hardware-perf-macos", out)
        rc, out = plan("devices", dict(base, suite="gallery"))
        self.assertNotIn("hardware-perf", out)  # another suite picked: not Wright's

    def test_compare_wide(self):
        form = {"linux": False, "windows": False, "mac": False, "suite": "off", "usb_phone": True,
                "farm": "Valdi vs Vieww · wide (phones + machines)"}
        rc, out = plan("devices", form)
        self.assertEqual(rc, 0, out)
        for leg in ("linux-x64", "linux-arm64", "windows-x64", "windows-arm64", "macos-arm64", "macos-x64"):
            self.assertIn(f"compare-machines ({leg})", out)
        for job in ("compare-farm", "compare-usb", "compare-report"):
            self.assertIn(job, out)
        # A branch: the hosted machines and the report, nothing self-hosted or paid.
        rc, out = plan("devices", form, ref="refs/heads/topic")
        self.assertEqual(rc, 0, out)
        self.assertIn("compare-machines (windows-arm64)", out)
        self.assertIn("compare-farm: runs from main only", out)
        # The narrow comparison stays phones only.
        rc, out = plan("devices", dict(form, farm="Valdi vs Vieww (Android)", usb_phone=False))
        self.assertEqual(rc, 0, out)
        self.assertNotIn("compare-machines", out)
        self.assertNotIn("compare-usb", out)

    def test_compare_quick(self):
        rc, out = plan("devices", {"linux": False, "windows": False, "mac": False, "suite": "off",
                                   "usb_phone": False, "farm": "Valdi vs Vieww · quick (Vieww only, ~$2)"})
        self.assertEqual(rc, 0, out)
        self.assertIn("compare-farm", out)
        self.assertNotIn("compare-machines", out)

    def test_compare_firebase(self):
        rc, out = plan("devices", {"linux": False, "windows": False, "mac": False, "suite": "off",
                                   "usb_phone": False, "farm": "Vieww on Firebase Test Lab (free)"})
        self.assertEqual(rc, 0, out)
        self.assertIn("compare-vieww-apk", out)
        self.assertIn("compare-flutter-apk", out)
        self.assertIn("compare-firebase", out)
        self.assertIn("compare-valdi-apk", out)
        for aws in ("compare-farm", "compare-report"):
            self.assertNotIn(aws, out)

    def test_firebase_iphone(self):
        # One iPhone on Firebase's free plan: the signed .ipa and the one run,
        # and none of Device Farm's jobs.
        form = {"linux": False, "windows": False, "mac": False, "suite": "off",
                "usb_phone": False, "farm": "Vieww on Firebase Test Lab · one iPhone (free)"}
        rc, out = plan("devices", form)
        self.assertEqual(rc, 0, out)
        self.assertIn("farm-ipa", out)
        self.assertIn("firebase-iphone", out)
        for other in ("farm-iphones", "farm-apk", "farm-report", "compare-firebase"):
            self.assertNotIn(other, out)
        # A branch runs nothing: both jobs are the farm's.
        rc, out = plan("devices", form, ref="refs/heads/topic")
        self.assertEqual(rc, 1, out)
        self.assertIn("firebase-iphone: runs from main only", out)
        # Device Farm's iPhones still build the same .ipa and no Firebase run.
        rc, out = plan("devices", dict(form, farm="iPhone"))
        self.assertEqual(rc, 0, out)
        self.assertIn("farm-ipa", out)
        self.assertIn("farm-iphones", out)
        self.assertNotIn("firebase-iphone", out)

    def test_compare_from_a_branch(self):
        # A branch builds Flutter's APK, which needs no secret, and no phone runs.
        rc, out = plan("devices", {"linux": False, "windows": False, "mac": False, "suite": "off",
                                   "usb_phone": False, "farm": "Vieww on Firebase Test Lab (free)"},
                       ref="refs/heads/topic")
        self.assertEqual(rc, 0, out)
        self.assertIn("compare-firebase: runs from main only", out)
        self.assertIn("compare-vieww-apk: runs from main only", out)
        self.assertNotIn("compare-flutter-apk: runs from main only", out)

    def test_apps_on_firebase(self):
        # CI-01: one app's own scenario a day, in turn, or the one named.
        form = {"linux": False, "windows": False, "mac": False, "suite": "off", "usb_phone": False,
                "farm": "App on Firebase Test Lab · snapsearch"}
        rc, out = plan("devices", form)
        self.assertEqual(rc, 0, out)
        self.assertIn("snapsearch · farm-apk", out)
        self.assertIn("snapsearch · farm", out)
        for other in ("upxcale", "vavlt", "soma", "three"):
            self.assertNotIn(f"{other} · farm", out)
        self.assertNotIn("compare-firebase", out)
        rc, out = plan("devices", dict(form, farm="Apps on Firebase Test Lab (free · today's app)"))
        self.assertEqual(rc, 0, out)
        self.assertEqual(out.count("· farm-apk"), 1, out)
        # The bundle is one run for every app inside it.
        rc, out = plan("devices", dict(form, farm="App on Firebase Test Lab · bundle"))
        self.assertEqual(rc, 0, out)
        self.assertIn("bundle · farm-apk", out)
        self.assertNotIn("snapsearch · farm", out)
        # A branch builds the APK but runs no phones.
        rc, out = plan("devices", form, ref="refs/heads/topic")
        self.assertIn("farm: runs from main only", out)

    def test_farm_rotation(self):
        import datetime
        import importlib.machinery
        import importlib.util
        loader = importlib.machinery.SourceFileLoader("projects_mod", os.path.join(ROOT, "ci/projects"))
        spec = importlib.util.spec_from_loader("projects_mod", loader)
        mod = importlib.util.module_from_spec(spec)
        loader.exec_module(mod)
        apps = ["a", "b", "c"]
        day = datetime.date(2026, 11, 28)
        seen = {mod.farm_app_for(apps, "", day + datetime.timedelta(days=i)) for i in range(3)}
        self.assertEqual(seen, set(apps), "three days cover three apps")
        self.assertEqual(mod.farm_app_for(apps, "b", day), "b")
        self.assertIsNone(mod.farm_app_for(apps, "zzz", day))

    def test_release_publish_waits(self):
        rc, out = plan("release", {"mode": "publish", "include_machines": False, "version": "2.0.0"})
        self.assertEqual(rc, 0, out)
        self.assertIn("waits for approval", out)
        self.assertIn("wright · installers-release", out)
        self.assertIn("viewwsite · deploy", out)
        rc, out = plan("release", {"mode": "rehearse"})
        self.assertNotIn("deploy", out)
        self.assertNotIn("approval", out)

    def test_every_project_in_dropdown(self):
        with open(os.path.join(ROOT, ".github/workflows/1-check.yml")) as f:
            text = f.read()
        for name in ("vieww", "wright", "vavlt", "viewwsite", "U"):
            self.assertIn(f"          - {name}\n", text)


    def test_every_app_builds_with_the_same_dist_profile(self):
        # BLD-01: one profile, copied between markers, kept equal by --check.
        import subprocess
        out = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "ci/lib/app_profile.py"),
                              "--check"], capture_output=True, text=True)
        self.assertEqual(out.returncode, 0, out.stdout + out.stderr)

    def test_every_mobile_app_runs_its_tests_in_ci(self):
        # CI-01: a check job per app, and the build jobs use --profile dist.
        with open(os.path.join(ROOT, "ci/kinds/mobile-app.toml")) as f:
            kind = f.read()
        self.assertIn('id = "check"', kind)
        for name in ("android", "ios"):
            with open(os.path.join(ROOT, f"ci/kinds/mobile-app/{name}.toml")) as f:
                self.assertIn("--profile dist", f.read(), name)
        for app in ("snapsearch", "upxcale", "vavlt", "three", "soma"):
            with open(os.path.join(ROOT, f"apps/{app}/ci.toml")) as f:
                self.assertIn("[test]", f.read(), app)

    def test_every_mobile_app_has_an_icon(self):
        # The builds of the mobile-app kind check for one; say so before that.
        import app_icons
        import glob
        import tomllib
        icons = app_icons.apps()
        for path in glob.glob(os.path.join(ROOT, "apps", "*", "ci.toml")):
            with open(path, "rb") as f:
                m = tomllib.load(f)
            if m["kind"] != "mobile-app":
                continue
            self.assertIn(m["name"], icons, "[icon] in ci.toml")
            app_icons.check(os.path.dirname(path))
            with open(os.path.join(os.path.dirname(path), "icon/res/values/app.xml")) as f:
                self.assertIn(m["icon"]["ground"], f.read(), "run ci/lib/app_icons.py write")


if __name__ == "__main__":
    unittest.main()
