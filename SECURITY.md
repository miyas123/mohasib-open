# Security | الأمان

[English](#english) | [العربية](#العربية)

## English

### Report a problem

Please do not write about a security problem in a public issue. Report it privately on GitHub:

**[Report a vulnerability](https://github.com/miyas123/mohasib-open/security/advisories/new)** (or the *Security* tab, then *Report a vulnerability*)

Only you and the maintainer can read the report. Please include:

- the version, and whether it is Windows or Android
- the steps that show the problem, with sample data and never a real shop's data
- what someone could do with it

One person maintains this project in their free time, so no reply time is promised. When a fix is ready it is published in a new release, and the advisory names you unless you prefer otherwise.

If the button is missing, open an issue that says only that you have a security report, without any detail.

### Supported versions

Fixes go into the latest release only.

### What to expect from the design

Knowing these limits helps you decide whether something is a vulnerability:

- **On the network:** the manager's device listens on the shop's Wi‑Fi (TCP 47321, or one of the next nine ports, and UDP 47322). Messages are encrypted with a key for each device (XChaCha20‑Poly1305), which is handed over by a one-time code that lasts 15 minutes. Whoever sees that code in time can pair a device, so show it only to the employee.
- **On the device:** the database is not encrypted. Someone who can open the device's files can read it. The PIN stops people from using the app, not from reading the files.
- **Backup files are not encrypted**, and they contain all the shop's data and the keys of paired devices. Keep them somewhere safe.
- **`devserver`** (`npm run dev`) is a development tool on `127.0.0.1` without access control. Never open it to a network.

Something that gets past the encryption, pairing, or an employee's permissions, or that lets a file or message run code, is a vulnerability. Please report it.

## العربية

<div dir="rtl">

### الإبلاغ عن مشكلة

لا تكتب عن مشكلة أمنية في Issue عام. أبلغ عنها بشكل خاص على GitHub:

**[الإبلاغ عن ثغرة](https://github.com/miyas123/mohasib-open/security/advisories/new)** (أو تبويب Security ثم Report a vulnerability)

لا يقرأ البلاغ غيرك وغير صاحب المشروع. اذكر الإصدار والنظام، والخطوات التي تُظهر المشكلة ببيانات تجريبية لا ببيانات محل حقيقي، وما الذي يمكن فعله بها. المشروع يديره شخص واحد في وقت فراغه، فلا موعد محدداً للرد. الإصلاح يُنشر في إصدار جديد.

إن لم يظهر الزر فافتح Issue تقول فيه فقط إن لديك بلاغاً أمنياً، بلا أي تفاصيل.

الإصلاحات للإصدار الأخير فقط.

### حدود التصميم

- **على الشبكة:** جهاز المدير يستقبل على واي فاي المحل، والرسائل مشفّرة بمفتاح لكل جهاز. رمز الربط لجهاز واحد وصالح 15 دقيقة، ومن يراه في وقته يستطيع ربط جهاز، فلا تعرضه إلا على الموظف.
- **على الجهاز:** قاعدة البيانات غير مشفّرة، ورمز الدخول يمنع استعمال البرنامج لا قراءة الملفات.
- **ملفات النسخ غير مشفّرة**، وفيها كل بيانات المحل ومفاتيح الأجهزة المربوطة. احفظها في مكان آمن.
- **`devserver`** أداة تطوير على الجهاز نفسه بلا حماية. لا تفتحها على شبكة.

</div>
