"""Makes the locked PDFs next to this file out of offer.pdf, which Edge printed. Needs pypdf and cryptography.
The password is "geheim 12". lying.heic was made with the heifer crate: its pixels lie on their side, and it has a place in it."""

from pathlib import Path
from pypdf import PdfReader, PdfWriter

here = Path(__file__).parent
for name, how, user in [
    ("locked_old.pdf", "RC4-128", "geheim 12"),
    ("locked_mid.pdf", "AES-128", "geheim 12"),
    ("locked.pdf", "AES-256", "geheim 12"),
    ("only_printing.pdf", "AES-256", ""),
]:
    w = PdfWriter()
    for page in PdfReader(here / "offer.pdf").pages:
        w.add_page(page)
    w.encrypt(user, "of the owner", algorithm=how)
    w.write(here / name)
