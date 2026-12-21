#!/bin/sh
set -eu
adb install -r mobile/android/app/build/outputs/apk/debug/app-debug.apk
adb logcat -c
adb shell am start -n org.ruistudio.mobile/.MainActivity --ez rui_smoke true
for i in $(seq 1 90); do
    if adb logcat -d -s RUI_SMOKE:I '*:S' | grep -q RUI_SMOKE_OK; then
        exit 0
    fi
    sleep 2
done
adb logcat -d -s RUI_SMOKE:I '*:S'
exit 1
