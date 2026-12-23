# Build and release | البناء والنشر

[English](#english) | [العربية](#العربية)

## English

**Windows installer:** on Windows, run `npm install`, then `npx tauri build`. The result is in `target/release/bundle/nsis/`.

**Android:** install the Android SDK and NDK, then:

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
npx tauri android init
npx tauri icon app/icons/icon.json -o icons-out && cp -r icons-out/android/. app/gen/android/app/src/main/res/
node scripts/android-patch.mjs
npx tauri android build --apk --target aarch64 armv7
```

**On GitHub:** `.github/workflows/release.yml` runs the tests, builds both apps and drives the built apps on Windows and on Android emulators. It works in a fork with no setup, and the files are unsigned.

**Signing:** add these repository secrets (Settings, Secrets and variables, Actions).

| Secret | Value |
|---|---|
| `ANDROID_KEYSTORE` | A PKCS12 keystore in base64 |
| `ANDROID_KEYSTORE_PASSWORD` | Its password |
| `WINDOWS_CERT`, `WINDOWS_CERT_PASSWORD` | Optional: a code-signing certificate (.pfx) in base64, and its password |

Create an Android key once and keep a copy. If you lose it, users cannot install updates over the app they have:

```bash
keytool -genkeypair -keystore android.p12 -storetype PKCS12 -alias mohasib -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 android.p12
```

**Release:** push a tag such as `v1.0.1`. Without the Android key the files are built but no release is published, because Android does not install unsigned apps.

**Your own copy:** change `identifier` and `productName` in `app/tauri.conf.json`, and the package name `app.mohasib.community` in `scripts/MainActivity.kt`, `scripts/android-patch.mjs` and `tests/device.mjs`.

## العربية

<div dir="rtl">

**مثبّت ويندوز:** على ويندوز نفّذ `npm install` ثم `npx tauri build`. الملف في `target/release/bundle/nsis/`.

**أندرويد:** ثبّت Android SDK وNDK، ثم نفّذ الأوامر الخمسة المكتوبة أعلاه.

**على GitHub:** الملف `.github/workflows/release.yml` يشغّل الاختبارات ويبني النسختين، ثم يشغّل المبني نفسه على ويندوز وعلى محاكي أندرويد. يعمل في أي نسخة (Fork) بلا إعداد، والملفات عندها غير موقّعة.

**التوقيع:** أضف الأسرار المذكورة في الجدول أعلاه من Settings ثم Secrets and variables ثم Actions. مفتاح أندرويد يُنشأ مرة واحدة بالأمرين أعلاه. احتفظ بنسخة منه، فإن ضاع لا يستطيع المستخدمون تثبيت التحديث فوق النسخة الموجودة عندهم. شهادة ويندوز اختيارية.

**نشر إصدار:** ادفع وسماً مثل `v1.0.1`. بلا مفتاح أندرويد تُبنى الملفات ولا يُنشر إصدار، لأن أندرويد لا يثبّت تطبيقاً غير موقّع.

**نسختك الخاصة:** غيّر `identifier` و`productName` في `app/tauri.conf.json`، واسم الحزمة `app.mohasib.community` في `scripts/MainActivity.kt` و`scripts/android-patch.mjs` و`tests/device.mjs`.

</div>
