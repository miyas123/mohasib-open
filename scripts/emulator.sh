#!/usr/bin/env bash
# يشغّل محاكي أندرويد على جهاز GitHub (لينكس مع KVM) وينتظر إقلاعه:  scripts/emulator.sh 37.0
# صورة google_apis من أندرويد 11 (30) وما بعده تشغّل مكتبات ARM التي نبنيها للهواتف، وتسمح بفحص صفحة التطبيق
# (tests/device.mjs). أمام كاميرته صورة باركود (tests/barcode.png).
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "يعمل على أجهزة GitHub Actions المؤقتة فقط (يحذف منها أدوات لا تلزم)"; exit 1; }
sudo rm -rf "$ANDROID_HOME/ndk" /usr/share/dotnet # قرص المحاكي يحتاج 8 غيغابايت خالية
echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm4all.rules >/dev/null
sudo udevadm control --reload-rules
sudo udevadm trigger --name-match=kvm
export ANDROID_AVD_HOME="$HOME/.android/avd"
mkdir -p "$ANDROID_AVD_HOME"
image="system-images;android-$1;google_apis;x86_64"
(yes || true) | "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" --install platform-tools emulator "$image" >/dev/null
echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" create avd -n mohasib -k "$image" -d pixel_6 >/dev/null
nohup "$ANDROID_HOME/emulator/emulator" -avd mohasib -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -memory 4096 \
  -camera-back "imagefile:$PWD/tests/barcode.png" -camera-front emulated >emulator.log 2>&1 &
pid=$!
adb="$ANDROID_HOME/platform-tools/adb"
for _ in $(seq 150); do
  kill -0 $pid 2>/dev/null || break
  if [ "$("$adb" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then
    echo "أقلع المحاكي بعد $SECONDS ثانية"
    # أول إقلاع يثقله دقائق، فتظهر نوافذ «لا يستجيب» لبرامج النظام فوق التطبيق وتأخذ اللمسات والأزرار: تُمنع قبل أن يهدأ
    "$adb" shell settings put global hide_error_dialogs 1
    for _ in $(seq 60); do
      load=$("$adb" shell uptime | sed 's/.*average: *\([0-9]*\).*/\1/') || load=
      [ "${load:-0}" -ge 4 ] || break
      sleep 5
    done
    echo "هدأ بعد $SECONDS ثانية (الحمل ${load:-؟})"
    exit 0
  fi
  sleep 2
done
tail -50 emulator.log
exit 1
