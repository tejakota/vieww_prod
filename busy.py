# Every app on the USB phone: CPU, GPU, the three launches in which it chooses
# for itself, and then once more with the phone's other apps open behind it.
# Writes phone-out/busy.txt: the app's own measurement lines and little else.
import subprocess,time,os
PK="dev.vieww.bundle"; APPS=["snapsearch","upxcale","soma","three","twin","vavlt","u","travelnn"]
OTHERS=["com.android.chrome","com.google.android.youtube","com.google.android.apps.maps","com.android.camera",
        "com.google.android.apps.photos","com.miui.gallery","com.android.vending","com.google.android.gm",
        "com.android.settings","com.google.android.apps.messaging","com.whatsapp","com.instagram.android",
        "com.facebook.katana","com.google.android.apps.docs","com.spotify.music","com.google.android.calendar"]
def sh(c): return subprocess.run(["adb","shell",c],capture_output=True,text=True,errors="replace").stdout
os.makedirs("phone-out",exist_ok=True); out=open("phone-out/busy.txt","w")
def say(*a):
    print(*a,flush=True); out.write(" ".join(str(x) for x in a)+"\n"); out.flush()
def mem(): return " ".join(l.split()[1] for l in sh("cat /proc/meminfo").splitlines()[:3])
def alive(pkgs): return [p for p in pkgs if sh(f"pidof {p}").strip()]
def play(app,scenario,name):
    sh(f"am force-stop {PK}"); sh("logcat -b all -c"); time.sleep(1); sh("input keyevent KEYCODE_WAKEUP")
    before=mem()
    sh(f"am start -W -a com.google.intent.action.TEST_LOOP -t application/javascript --ei scenario {scenario} -n {PK}/android.app.NativeActivity")
    t=time.time(); done=False
    while time.time()-t<90 and not done:
        time.sleep(3); done='"ev":"done"' in sh("logcat -d -v raw | grep __MW__ | tail -2").replace(" ","")
    lines=sh("logcat -b all -d -v brief").splitlines()
    crash=any("Fatal signal" in l for l in lines) and any(PK in l for l in lines)
    say(f"=== {app} {name}", "DONE" if done else "NOT FINISHED", f"{time.time()-t:.0f}s", "CRASH" if crash else "", "| kB total/free/available before:", before)
    for l in lines:
        if "__MW__" in l: say(l[l.index("__MW__"):][:6000])
        elif "vieww" in l and any(k in l for k in ("rasterizer","start-up","vieww farm","Ending","did not finish")): say("  log:",l[:300])
sh("logcat -G 8M"); sh("svc power stayon usb"); sh("input keyevent KEYCODE_WAKEUP"); sh("wm dismiss-keyguard")
say("phone:",sh("getprop ro.product.model").strip(),"android",sh("getprop ro.build.version.release").strip())
say("display:",[l.strip()[:160] for l in sh("dumpsys display").splitlines() if "fps=" in l][:2])
have=[p for p in OTHERS if f"package:{p}\n" in sh("pm list packages")+"\n"]
say("other apps on this phone:",have); say("of them already running:",alive(have)); say("kB total/free/available:",mem())
for i,app in enumerate(APPS):
    for path,n in ((1,"cpu"),(2,"gpu"),(4,"auto-1"),(5,"auto-2"),(6,"auto-3")):
        play(app,i*6+path,n)
sh(f"am force-stop {PK}")
say("##### opening the other apps")
for p in have:
    sh(f"monkey -p {p} -c android.intent.category.LAUNCHER 1"); time.sleep(6)
    say("opened",p,"| kB total/free/available:",mem())
sh("input keyevent KEYCODE_HOME"); time.sleep(5)
say("still running after all were opened:",alive(have)); say("kB total/free/available:",mem())
for i,app in enumerate(APPS):
    play(app,len(APPS)*6+2+i,"busy")
    say("others still running:",len(alive(have)),"of",len(have))
sh(f"am force-stop {PK}"); sh("svc power stayon false")
say("finished")
