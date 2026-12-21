#!/bin/sh
set -eu
adb install -r mobile/android/app/build/outputs/apk/debug/app-debug.apk
adb logcat -c
adb shell am start -n org.ruistudio.mobile/.MainActivity --ez rui_smoke true
editor_ok=0
for i in $(seq 1 90); do
    if adb logcat -d -s RUI_SMOKE:I '*:S' | grep -q RUI_SMOKE_OK; then
        editor_ok=1
        break
    fi
    sleep 2
done
if [ "$editor_ok" -ne 1 ]; then
    adb logcat -d -s RUI_SMOKE:I '*:S'
    exit 1
fi
adb install -r "$RUNNER_TEMP/generated-rui.apk"
adb logcat -c
adb shell am start -n org.ruistudio.generated.greeting/android.app.NativeActivity
for i in $(seq 1 45); do
    if adb logcat -d -s RUI_APP:I '*:S' | grep -q RUI_ANDROID_FRAME; then exit 0; fi
    sleep 2
done
adb shell dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity' || true
adb logcat -d -t 500 -s RUI_APP:I AndroidRuntime:E libc:F DEBUG:F '*:S' || true
exit 1
