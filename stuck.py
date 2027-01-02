# Launch the bundle over and over until one launch says nothing, then save
# what the phone knows about it. Run:  python3 stuck.py        (up to 200 launches)
#                                      python3 stuck.py 400 full  (400; each played to its end)
# Writes phone-out/stuck-*.txt. Send those files back.
import subprocess,time,os,sys
PK="dev.vieww.bundle"; ACT=f"{PK}/android.app.NativeActivity"
N=int(sys.argv[1]) if len(sys.argv)>1 else 200; FULL="full" in sys.argv
def sh(c,t=60):
    try: return subprocess.run(["adb","shell",c],capture_output=True,text=True,errors="replace",timeout=t).stdout
    except subprocess.TimeoutExpired: return f"<<adb shell timed out after {t}s: {c}>>\n"
os.makedirs("phone-out",exist_ok=True)
def save(name,text):
    open(f"phone-out/stuck-{name}.txt","w").write(text); print("  saved",f"phone-out/stuck-{name}.txt",len(text.splitlines()),"lines",flush=True)
def said(): return sh("logcat -d -v raw | grep -c -e __MW__ -e 'start-up 1 of 4'").strip() not in ("","0")
sh("logcat -G 16M"); sh("svc power stayon usb"); sh("input keyevent KEYCODE_WAKEUP"); sh("wm dismiss-keyguard")
print("phone:",sh("getprop ro.product.model").strip(),"| launches:",N,"| each played to its end" if FULL else "| each stopped once it has started",flush=True)
SCEN=[1,2,4,5,6]  # snapsearch: cpu, gpu, and the three self-choosing launches
t0=time.time()
for k in range(N):
    s=SCEN[k%len(SCEN)]
    sh(f"am force-stop {PK}"); sh("logcat -b all -c"); time.sleep(1); sh("input keyevent KEYCODE_WAKEUP")
    started=sh(f"am start -W -a com.google.intent.action.TEST_LOOP -t application/javascript --ei scenario {s} -n {ACT}",t=30)
    t=time.time(); ok=False
    while time.time()-t<25 and not ok:
        time.sleep(1); ok=said()
    if ok:
        if FULL:
            t=time.time()
            while time.time()-t<80 and '"ev":"done"' not in sh("logcat -d -v raw | grep __MW__ | tail -2").replace(" ",""): time.sleep(3)
        else: time.sleep(2)
        print(f"launch {k+1} scenario {s}: spoke",flush=True); continue
    print(f"launch {k+1} scenario {s}: SILENT for 25 s after {time.time()-t0:.0f} s of trying. Saving.",flush=True)
    pid=sh(f"pidof {PK}").strip()
    info=[f"launch {k+1}, scenario {s}, pid '{pid}'","--- am start said:",started,
          "--- threads (ps -T):",sh(f"ps -T -p {pid} -o TID,S,PCPU,TIME,NAME,CMD") if pid else "no process",
          "--- process state:",sh(f"cat /proc/{pid}/status 2>&1 | head -12") if pid else "",
          "--- activity:",sh(f"dumpsys activity activities | grep -B2 -A12 {PK} | head -80"),
          "--- focus:",sh("dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'"),
          "--- libraries mapped:",sh(f"run-as {PK} cat /proc/{pid}/maps 2>&1 | grep -c '\\.so'") if pid else ""]
    save("state","\n".join(info)); save("log-at-25s",sh("logcat -b all -d -v threadtime",t=120))
    # Touch it: a main thread that is stuck makes Android write down every
    # thread's stack ("not responding").
    for _ in range(4): sh("input tap 540 1200"); time.sleep(1)
    time.sleep(15)
    save("log-after-touch",sh("logcat -b all -d -v threadtime",t=120))
    save("not-responding",sh("dumpsys dropbox --print data_app_anr 2>&1 | tail -n 1500",t=120))
    save("threads-later",sh(f"ps -T -p {pid} -o TID,S,PCPU,TIME,NAME,CMD") if pid else "no process")
    break
else:
    print(f"no silent launch in {N} launches ({time.time()-t0:.0f} s)",flush=True)
sh(f"am force-stop {PK}"); sh("svc power stayon false")
print("finished",flush=True)
