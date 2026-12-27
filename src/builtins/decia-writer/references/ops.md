# Decia Writer Pipeline Ops (`writer_edit`)

Chain operations with `|` inside the `pipeline` string. Always end with `save()` to persist changes atomically.

## Document Lifecycle
- `open("path.docx")` — load an existing `.docx` (preserves untouched styles, XML, images, headers/footers).
- `new("path.docx")` — create a blank `.docx` with styles & numbering ready.
- `save()` / `save("other.docx")` / `save(pdf=true)` — write atomically to disk; with `pdf=true`, also exports `<same_name>.pdf` next to the `.docx`.
- `export_pdf("out.pdf")` — export a PDF (uses LibreOffice headless if installed, else headless Edge/Chrome).
- `close()` — release the in-memory session document.

## Reading / Exporting
- `export_html("out.html")` — write a clean HTML preview of the document.

## Paragraph & Content Ops (0-based block index)
Common style kwargs on `append`, `insert`, `insert_after`, `set_para`, `style`:
- `bold=true|false`, `italic=true|false`, `underline=true|false`, `strike=true|false`
- `font="B Titr"` (applies to `w:cs` for RTL/complex script and `w:ascii`/`w:hAnsi` for LTR)
- `size=12` (points; stored as half-points `24` in OOXML)
- `color="#1E40AF"` (hex RGB)
- `align="auto|left|center|right"` (default `"auto"`: automatically aligns RTL paragraphs right and LTR paragraphs left; omit for normal text)
- `justify="default|low|medium|high"` (optional Word Justify modes for long paragraphs — `low`/`medium`/`high` use Kashida justification for Persian/Arabic)
- `dir="auto|rtl|ltr"` (`auto` detects Persian/Arabic and sets `<w:bidi/>` + `<w:rtl/>`)
- `heading=1..6` (sets `Heading1`..`Heading6`)
- `list="bullet|number"` (sets `ListParagraph` + `numPr`)

Ops:
- `append("text", ...)` — append a paragraph at the end.
- `insert(index, "text", ...)` — insert a paragraph before `index`.
- `insert_after(index, "text", ...)` — insert a paragraph after `index`.
- `set_para(index, "text", ...)` — replace text (and optional styles) of paragraph `index`.
- `style(index, ...)` — update formatting of paragraph `index` without changing its text.
- `delete(index)` — delete block at `index`.
- `delete_range(from, to)` — delete inclusive block range `[from..=to]`.
- `replace_text("find", "replace", all=true)` — find & replace text across paragraphs (re-checks edited paragraphs).
- `page_break()` — append a page break.

## HTML & Tables
- `import_html("<h1>Title</h1><p dir='rtl'>متن</p>")` — replace body with parsed HTML.
- `append_html("<ul><li>یک</li><li>دو</li></ul>")` — append parsed HTML blocks.
- `table([["Col A","Col B"],["1","2"]])` — append a bordered table from a JSON 2D array.

## Header & Footer
- `set_header("text", align="center", dir="auto", font="...", size=10)`
- `set_footer("text", align="center", dir="auto", font="...", size=9)`

## Example (Persian + English)
```
new("Desktop/report.docx") | set_header("گزارش پروژه", align="center", dir="rtl") | append("گزارش ماهانه", heading=1, dir="rtl", font="B Titr", size=16) | append("Summary in English", bold=true, size=11) | append("مورد اول", list="bullet", dir="rtl") | append("مورد دوم", list="bullet", dir="rtl") | save()
```
