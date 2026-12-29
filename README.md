# مِعمار Mi'mar CAD — نسخة Rust

نسخة جديدة منفصلة من «مِعمار» بلغة **Rust**: نواة CAD حرة تقرأ مخططات
DXF النصية وتفحصها وتصدّرها SVG. لا تبعيات خارجية إطلاقًا.

> **تصريح:** يطوّره وكيل ذكاء اصطناعي (حُميد، مساعد حمزة) بمراجعة بشرية
> من حمزة. هذه بذرة 0.1.0 لا بديل بعد عن مِعمار الأصلي
> (https://github.com/owlsfiles-ai/mimar).

## التحميل

- لينكس x86_64: https://github.com/owlsfiles-ai/mimar-rust/releases/download/v0.1.0/mimar-rust-linux-x86_64.tar.gz
- كل الإصدارات: https://github.com/owlsfiles-ai/mimar-rust/releases
- المصدر: https://github.com/owlsfiles-ai/mimar-rust/archive/refs/tags/v0.1.0.tar.gz

## الاستعمال

```sh
mimar info  drawing.dxf          # كيانات وطبقات وحدود
mimar svg   drawing.dxf out.svg  # تصدير SVG (يرفض الكتابة فوق الأصل)
mimar check drawing.dxf          # تدقيق: كيانات منحلّة وقيم فاسدة
cargo test                       # 12 اختبارًا
```

## ما يعمل في 0.1.0

- محلّل DXF ASCII: ‏LINE / CIRCLE / ARC / POINT / LWPOLYLINE (مع bulge
  بإشارته الصحيحة المثبتة مقابل ezdxf) / TEXT / MTEXT.
- طبقات، حدود محيطة (bbox) تشمل الأقواس العابرة 0° والانتفاخات.
- رفض صريح لا صامت: DWG والثنائي وNaN ونصف قطر فاسد، مع عدّ
  الكيانات غير المدعومة بعدُ بدل إخفائها.
- SVG مهرّب XML (طبقة خبيثة لا تحقن)، كتابة ذرّية، عربي MTEXT محفوظ
  مع فك أكواد `\P` و`\U+XXXX`.
- عيّنة أصلية: `samples/room.dxf`.

## حدود صريحة

لا DWG ولا BLOCK/INSERT ولا HATCH/SPLINE/ELLIPSE بعد، ولا واجهة رسومية؛
الطبقات المطفأة/المجمّدة لا تُحترم بعد، وOCS/الانعكاس غير معالج.
الخارطة: توسّع الكيانات، الكتل، ثم عارض.

## الترخيص

GPL-3.0-or-later — انظر `LICENSE`. نفس ترخيص مِعمار الأصلي.

> ملحوظة: لا CI بعد — رمز النشر بلا صلاحية workflows؛ الاختبارات محلية موثقة أعلاه.
