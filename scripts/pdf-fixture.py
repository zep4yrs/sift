"""Place the synthetic OCR test sheet on one PDF page for the download tests."""
from pathlib import Path
import pymupdf
out = Path(__file__).resolve().parent.parent / "src-tauri" / "fixtures"
for stem in ["linear", "advanced"]:
    with pymupdf.open() as doc:
        page = doc.new_page(width=720, height=420)
        page.insert_image(page.rect,filename=str(out / (stem+".png")))
        doc.save(out / (stem+".pdf"), deflate=True)
