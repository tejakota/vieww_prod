# Every app on the USB phone, on the GPU path and on the path it picks itself.
# Writes phone-out/gaps.txt: the app's own measurement lines, nothing else.
import subprocess,time,os
PK="dev.vieww.bundle"; APPS=["snapsearch","upxcale","soma","three","twin","vavlt","u","travelnn"]
def sh(c): return subprocess.run(["adb","shell",c],capture_output=True,text=True,errors="replace").stdout
os.makedirs("phone-out",exist_ok=True); out=open("phone-out/gaps.txt","w")
def say(*a):
    print(*a,flush=True); out.write(" ".join(str(x) for x in a)+"\n"); out.flush()
sh("logcat -G 8M"); sh("svc power stayon usb"); sh("input keyevent KEYCODE_WAKEUP")
say("phone:",sh("getprop ro.product.model").strip(),"android",sh("getprop ro.build.version.release").strip())
say("display:",[l.strip()[:160] for l in sh("dumpsys display").splitlines() if "fps=" in l or "refreshRate" in l][:3])
for i,app in enumerate(APPS):
    for path,n in ((2,"gpu"),(4,"auto-1"),(5,"auto-2"),(6,"auto-3")):
        sh(f"am force-stop {PK}"); sh("logcat -b all -c"); time.sleep(1); sh("input keyevent KEYCODE_WAKEUP")
        sh(f"am start -W -a com.google.intent.action.TEST_LOOP -t application/javascript --ei scenario {i*6+path} -n {PK}/android.app.NativeActivity")
        t=time.time(); done=False
        while time.time()-t<70 and not done:
            time.sleep(3); done='"ev":"done"' in sh("logcat -d -v raw | grep __MW__ | tail -2").replace(" ","")
        lines=sh("logcat -b all -d -v brief").splitlines()
        crash=any("Fatal signal" in l and PK in "".join(lines) for l in lines)
        say(f"=== {app} {n}", "DONE" if done else "NOT FINISHED", f"{time.time()-t:.0f}s", "CRASH" if crash else "")
        for l in lines:
            if "__MW__" in l: say(l[l.index("__MW__"):][:6000])
            elif "vieww" in l and any(k in l for k in ("refresh","cadence","rasterizer","display period","Hz")): say("  log:",l[:300])
sh(f"am force-stop {PK}"); sh("svc power stayon false")
say("finished")
