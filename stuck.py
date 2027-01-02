# Launch the bundle over and over until one launch says nothing, then save
# what the phone knows about it. Run:  python3 stuck.py        (up to 200 launches)
#                                      python3 stuck.py 400 full  (400; each played to its end)
#                                      python3 stuck.py 150 lab   (as Test Lab does it: each played to
#                                        its end, the next started a second later with no stop between,
#                                        while the one before is still closing itself)
# Writes phone-out/stuck-*.txt. Send those files back.
import subprocess,time,os,sys
PK="dev.vieww.bundle"; ACT=f"{PK}/android.app.NativeActivity"
N=int(sys.argv[1]) if len(sys.argv)>1 else 200; LAB="lab" in sys.argv; FULL="full" in sys.argv or LAB
def sh(c,t=60):
    try: return subprocess.run(["adb","shell",c],capture_output=True,text=True,errors="replace",timeout=t).stdout
    except subprocess.TimeoutExpired: return f"<<adb shell timed out after {t}s: {c}>>\n"
os.makedirs("phone-out",exist_ok=True)
def save(name,text):
    open(f"phone-out/stuck-{name}.txt","w").write(text); print("  saved",f"phone-out/stuck-{name}.txt",len(text.splitlines()),"lines",flush=True)
def said(): return sh("logcat -d -v raw | grep -c -e __MW__ -e 'start-up 1 of 4'").strip() not in ("","0")
sh("logcat -G 16M"); sh("svc power stayon usb"); sh("input keyevent KEYCODE_WAKEUP"); sh("wm dismiss-keyguard")
print("phone:",sh("getprop ro.product.model").strip(),"| launches:",N,"| as Test Lab: no stop between launches" if LAB else "| each played to its end" if FULL else "| each stopped once it has started",flush=True)
ended=False  # the launch before this one played to its end and is closing itself
SCEN=[1,2,4,5,6]  # snapsearch: cpu, gpu, and the three self-choosing launches
t0=time.time()
for k in range(N):
    s=SCEN[k%len(SCEN)]
    if LAB and ended:
        time.sleep(1.2); sh("logcat -b all -c")
    else:
        sh(f"am force-stop {PK}"); sh("logcat -b all -c"); time.sleep(1); sh("input keyevent KEYCODE_WAKEUP")
    started=sh(f"am start -W -a com.google.intent.action.TEST_LOOP -t application/javascript --ei scenario {s} -n {ACT}",t=30)
    t=time.time(); ok=False
    while time.time()-t<25 and not ok:
        time.sleep(1); ok=said()
    if ok:
        if FULL:
            t=time.time()
            ended=False
            while time.time()-t<80 and not ended:
                time.sleep(0.5); ended='"ev":"done"' in sh("logcat -d -v raw | grep __MW__ | tail -2").replace(" ","")
        else: time.sleep(2)
        print(f"launch {k+1} scenario {s}: spoke"+("" if not FULL else ", ended" if ended else ", DID NOT END in 80 s"),flush=True); continue
    print(f"launch {k+1} scenario {s}: SILENT for 25 s after {time.time()-t0:.0f} s of trying. Saving.",flush=True)
    pid=sh(f"pidof {PK}").strip()
    # A process that is being killed and will not die has no name left for
    # pidof to find, but Android still lists it as the app's process.
    import re
    m=re.search(r"ProcessRecord\{\w+ (\d+):"+re.escape(PK),sh(f"dumpsys activity activities | grep -m3 'ProcessRecord.*{PK}'"))
    old=m.group(1) if m else ""
    if old:
        dying=[f"Android's process for the app: {old} (pidof says '{pid}')",
               "--- every thread of it (ps -A -T):",sh(f"ps -A -T -o PID,TID,S,PCPU,TIME,NAME,CMD | grep -e ' {old} ' -e PID"),
               "--- /proc status:",sh(f"cat /proc/{old}/status 2>&1 | head -14"),
               "--- each thread: name, state, and what in the kernel it waits in:",
               sh(f"for t in /proc/{old}/task/*; do echo \"$t $(cat $t/comm 2>&1) | $(grep State $t/status 2>&1) | wchan=$(cat $t/wchan 2>&1) | $(cat $t/stat 2>&1 | cut -c1-120)\"; done"),
               "--- open files of it:",sh(f"ls -l /proc/{old}/fd 2>&1 | head -60"),
               "--- kernel log, last lines:",sh("dmesg 2>&1 | tail -n 120")]
        save("dying-process","\n".join(dying))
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
