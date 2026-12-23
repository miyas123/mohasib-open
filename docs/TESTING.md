# Test results | نتائج الاختبار

[English](#english) | [العربية](#العربية)

## English

Version 1.0.0, run on Linux on 23 December 2026 against the code in this repository.

| Test | Command | Result |
|---|---|---|
| Core: postings, reports, sales, purchases, returns, payroll, assets, installments, cheques, shifts, production, permissions, Wi‑Fi sync, backup, and every command documented in [API.md](API.md) | `npm test` | 60 of 60 passed |
| Manager and employee devices, 33 checks, run twice from scratch | `npm run test:devices` | 66 of 66 passed |
| Edge cases: voiding an old sale, negative stock, tampered employee price | `npm run test:audit` | 9 of 9 passed |
| The interface in Chromium: manager, employee, and restore on a third device | `npm run test:ui` | Passed |
| Desktop shell (Tauri) compiles on Linux | `cargo check -p mohasib` | Passed |

Close Mohasib before `npm test`: one test needs UDP port 47322.

GitHub repeated all of these on its own machines, then built the apps and drove the built files with `tests/device.mjs`. [Public log of the run](https://github.com/miyas123/mohasib-open/actions/runs/51414567471).

| Built app | What was done with it | Result |
|---|---|---|
| Windows installer | Installed and opened, shop set up, item and sale, PDF invoice, daily copy, closed and reopened with the data kept | Passed |
| Android 11 (32-bit libraries) and the newest Android (64-bit), on emulators | Setup and sale, on-screen keyboard, back button, barcode by camera and by reader, A4 and 80 mm print, PDF sharing, the phone as manager (screen off too) and as employee, sales waiting while the manager is off | Passed on both |
| Saving a backup to a file and restoring it on Android | On the newest Android only | Passed |

The published Android app is the same tested file, signed afterwards with the release key.

**Not tested:** a real phone, a real printer, a real barcode reader, and restoring from a file on Android 11. The Windows installer is not signed, so Windows shows a warning before it opens.

What the two-device test covers, each device being a separate process with its own database:

- Pairing: wrong code, code used twice, device paired twice.
- Sales in both directions, debts, payments, a new customer, a return and a void.
- Permissions: what an employee may not do, wrong PIN, hidden costs, a permission added later.
- Lost network: sales while the manager is off, the employee's app closed and reopened, both selling before reconnecting, the manager's address changed.
- The last piece sold on both devices.
- Purchase, stock transfer, stock count, price change and an edited invoice reaching the employee.
- Two employees selling at once, and a revoked device.
- The manager's device lost: restore from a file on a new one, and the employee continues without pairing again.
- At the end: both devices equal after a restart, trial balance and balance sheet balanced, stock equal to the books.

## العربية

<div dir="rtl">

الإصدار 1.0.0، شُغّلت على لينكس يوم 23 كانون الأول 2026 على الكود الموجود في هذا المستودع.

| الاختبار | الأمر | النتيجة |
|---|---|---|
| النواة: القيود والتقارير والبيع والشراء والمرتجعات والرواتب والأصول والأقساط والشيكات والورديات والتصنيع والصلاحيات ومزامنة الواي فاي والنسخ، وأن كل أمر موثّق في [API.md](API.md) | `npm test` | نجح 60 من 60 |
| جهاز مدير وجهاز موظف، 33 فحصاً أُعيدت مرتين من الصفر | `npm run test:devices` | نجح 66 من 66 |
| حالات دقيقة: إلغاء بيع قديم، مخزون سالب، سعر تلاعب به موظف | `npm run test:audit` | نجح 9 من 9 |
| الواجهة في متصفح Chromium: مدير وموظف واستعادة على جهاز ثالث | `npm run test:ui` | نجح |
| غلاف سطح المكتب (Tauri) يُترجم على لينكس | `cargo check -p mohasib` | نجح |

أغلق برنامج محاسب قبل `npm test`، فأحد الاختبارات يحتاج منفذ UDP رقم 47322.

أعاد GitHub هذه الاختبارات كلها على أجهزته، ثم بنى النسختين وشغّل المبني نفسه بـ `tests/device.mjs`. [سجل التشغيل العلني](https://github.com/miyas123/mohasib-open/actions/runs/51414567471).

| البرنامج المبني | ما جُرّب عليه | النتيجة |
|---|---|---|
| مثبّت ويندوز | تثبيت وفتح، وإعداد محل، وصنف وبيع، وفاتورة PDF، والنسخة اليومية، وإغلاق وفتح والبيانات باقية | نجح |
| أندرويد 11 (مكتبات 32) وأحدث أندرويد (64)، على محاكيين | الإعداد والبيع، ولوحة المفاتيح، وزر الرجوع، والباركود بالكاميرا وبالقارئ، والطباعة A4 و80 مم، ومشاركة PDF، والهاتف مديراً (والشاشة مطفأة أيضاً) وموظفاً، والبيع المنتظر والمدير مغلق | نجح على الاثنين |
| حفظ نسخة في ملف واستعادتها على أندرويد | على أحدث أندرويد فقط | نجح |

تطبيق أندرويد المنشور هو الملف المختبَر نفسه، ووُقّع بعد الاختبار بمفتاح الإصدار.

**لم يُجرَّب:** هاتف حقيقي، وطابعة حقيقية، وقارئ باركود حقيقي، والاستعادة من ملف على أندرويد 11. مثبّت ويندوز غير موقّع، فيُظهر ويندوز تحذيراً قبل فتحه.

ما يغطيه اختبار الجهازين، وكل جهاز برنامج مستقل بقاعدة بياناته:

- الربط: رمز خاطئ، ورمز يُستعمل مرتين، وجهاز يُربط مرتين.
- البيع في الاتجاهين، والديون والدفعات، وزبون جديد، ومرتجع وإلغاء.
- الصلاحيات: ما لا يحق للموظف، ورمز دخول خاطئ، والتكلفة مخفية، وصلاحية تُضاف لاحقاً.
- انقطاع الشبكة: بيع والمدير مغلق، وإغلاق برنامج الموظف وفتحه، وبيع الجهازين قبل عودة الاتصال، وتغيّر عنوان المدير.
- آخر قطعة تُباع على الجهازين.
- وصول الشراء والمناقلة والجرد وتغيير الأسعار وتعديل الفاتورة إلى الموظف.
- موظفان يبيعان معاً، وجهاز موقوف.
- ضياع جهاز المدير: استعادة من ملف على جهاز جديد، والموظف يكمل بلا ربط.
- في النهاية: الجهازان متطابقان بعد إعادة التشغيل، وميزان المراجعة والميزانية متوازنان، والمخزون يطابق الدفاتر.

</div>
