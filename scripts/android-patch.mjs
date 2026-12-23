// يعدّل مشروع أندرويد الذي يولّده Tauri (app/gen/android):
//  - ضغط مكتبات Rust داخل الـ APK (حجم أصغر بكثير للتنزيل).
//  - استهداف أندرويد 16: التطبيق الذي يستهدف 17 يُحجب على هاتف أندرويد 17 عن الشبكة المحلية (مزامنة الواي فاي) ما لم يطلب إذن
//    ACCESS_LOCAL_NETWORK. متجر Google يطلب 36 على الأقل (منذ أغسطس 2026)، وعند رفعه إلى 37 يلزم طلب الإذن في التطبيق.
//  - شاشة لا تختفي أطرافها تحت أشرطة النظام ولوحة المفاتيح، وزر الرجوع (scripts/MainActivity.kt).
//  - شاشة لا تعود إلى بدايتها (فتضيع السلة) حين يوصل قارئ باركود أو تُقرأ شريحة الاتصال.
//  - الطباعة ومشاركة الفواتير (Bridge في scripts/MainActivity.kt): الملف المشارَك من ذاكرة التطبيق المؤقتة عبر FileProvider.
//  - قراءة الباركود بالكاميرا، وفي إضافة Tauri 2.5.3 لا تعمل وحدها:
//    - منذ AGP 9 تحذف أداة التصغير R8 منشئات أصناف تُنشأ بالاسم، ومكتبة ML Kit تعتمد عليها: أول صورة من الكاميرا تغلق البرنامج.
//    - نموذج القراءة داخل البرنامج (ML Kit). الذي تطلبه الإضافة تنزّله خدمات Google عند أول مسح، وبلاها لا يُقرأ شيء.
//    - CameraX 1.5.1 التي تطلبها الإضافة لا تفتح الكاميرا على بعض هواتف أندرويد 17 (أُصلح في 1.5.2).
//  - توقيع الإصدار إن وُجد المفتاح: ANDROID_KEYSTORE_FILE و ANDROID_KEYSTORE_PASSWORD.
import { appendFileSync, copyFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';

const file = 'app/gen/android/app/build.gradle.kts';
const main = 'app/gen/android/app/src/main';
const activity = `${main}/java/app/mohasib/community/MainActivity.kt`;
const manifest = `${main}/AndroidManifest.xml`;
const paths = `${main}/res/xml/file_paths.xml`;
const changes = 'android:configChanges="';
let s = readFileSync(file, 'utf8');
const m = readFileSync(manifest, 'utf8');
const anchor = '    buildTypes {';
const release = 'getByName("release") {';
const target = /targetSdk = \d+/;
const deps = '\ndependencies {\n';
const libs = ['com.google.mlkit:barcode-scanning:17.3.0', ...['core', 'camera2', 'lifecycle', 'view'].map((n) => `androidx.camera:camera-${n}:1.5.3`)];
if (!s.includes(anchor) || !s.includes(release) || !target.test(s) || !s.includes(deps) || !m.includes(changes) || !existsSync(activity) || !m.includes('${applicationId}.fileprovider') || !existsSync(paths) || !readFileSync(paths, 'utf8').includes('<cache-path')) {
  console.error(`لم أجد موضع التعديل في ${file} أو ${main}`);
  process.exit(1);
}
s = s.replace(target, 'targetSdk = 36').replace(deps, deps + libs.map((l) => `    implementation("${l}")\n`).join(''));
appendFileSync('app/gen/android/gradle.properties', '\nandroid.r8.strictFullModeForKeepRules=false\n');
writeFileSync(manifest, m.replace(changes, `${changes}navigation|touchscreen|mcc|mnc|`));
copyFileSync('scripts/MainActivity.kt', activity);

let insert = `    packaging {
        jniLibs { useLegacyPackaging = true }
    }
`;
if (process.env.ANDROID_KEYSTORE_FILE) {
  insert += `    signingConfigs {
        create("release") {
            storeFile = file(System.getenv("ANDROID_KEYSTORE_FILE"))
            storeType = "pkcs12"
            storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("ANDROID_KEY_ALIAS") ?: "mohasib"
            keyPassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
        }
    }
`;
  s = s.replace(release, `${release}\n            signingConfig = signingConfigs.getByName("release")`);
  console.log('أُضيف توقيع الإصدار');
}
s = s.replace(anchor, insert + anchor);
writeFileSync(file, s);
console.log('عُدّل مشروع أندرويد');
