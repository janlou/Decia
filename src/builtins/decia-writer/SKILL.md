---
name: Decia Writer
description: Headless .docx & HTML writer with low-token range reading.
---
tools: writer_read, writer_edit
paths: bare name ("report.docx") -> project root. subfolder ("docs/report.docx") -> inside project (do NOT invent "exports/" unless asked). Quick Access: Desktop/..., Documents/..., Downloads/..., Home/... (outside project = asks user permission). absolute path ok.
writer_read(path?, mode=info|outline|range|search|header|footer, start?, count<=40, max_chars?, query?, max_hits?): omit path to reuse active session doc. never dumps full file.
writer_edit(pipeline): pipe-separated ops run in memory; stops on first error; returns 1-line summary. always end mutating pipeline with save().
ops: open(p) new(p) save(p?, pdf=true?) close() append(t,...) insert(i,t,...) insert_after(i,t,...) set_para(i,t,...) style(i,...) delete(i) delete_range(a,b) replace_text(find,repl,all=true) import_html(h) append_html(h) table(rows_json) page_break() set_header(t,...) set_footer(t,...) export_html(p) export_pdf(p?)
kwargs: bold italic underline strike font size(pt) color(#hex) dir=auto|rtl|ltr align=auto|left|center|right justify=default|low|medium|high heading=1..6 list=bullet|number
rules:
- indices are 0-based; check writer_read(mode="range") before set_para/delete/insert so you hit the exact block.
- omit align for normal text (default auto aligns RTL right, LTR left in Word; do NOT force align="right" on RTL).
- use justify=default|low|medium|high for long paragraphs (low/medium/high = Persian/Arabic Kashida).
- pass pdf=true inside save() (e.g. save(pdf=true)) to also export <same_name>.pdf alongside the .docx.
- read builtin://decia-writer/references/ops.md only if needed.
ex:
new("about.docx") | append("Title", heading=1, align="center") | append("Summary paragraph.", justify="default") | save()
new("report.docx") | set_header("گزارش", dir="rtl") | append("تیتر", heading=1, font="B Titr", size=16) | append("متن طولانی فارسی...", font="Vazirmatn", size=12, justify="low") | append("مورد اول", list="bullet") | save()
new("docs/mix.docx") | append("English LTR intro") | append("مقدمه فارسی", dir="rtl") | save()
new("Desktop/note.docx") | append("Quick note") | save()
open("report.docx") | set_para(2, "متن اصلاح‌شده") | replace_text("old","new") | save()
open() | append_html("<h2>Section</h2><ul><li>A</li><li>B</li></ul>") | save()
