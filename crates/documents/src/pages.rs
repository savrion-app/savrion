//! What Windows itself can do with pictures: draw the pages of a PDF, and write a JPEG. Nothing has to be downloaded for it.
//! Other systems have no such part here yet, and then a PDF only gives its text.

#[cfg(not(windows))]
pub struct Pages;

#[cfg(not(windows))]
impl Pages {
    pub fn open(_: &[u8], _: Option<&str>) -> Result<Pages, ()> {
        Err(())
    }
    pub fn count(&self) -> usize {
        0
    }
    pub fn save(&self, _: usize, _: &std::path::Path) -> Result<(), ()> {
        Err(())
    }
}

#[cfg(windows)]
pub use win::Pages;
#[cfg(all(windows, feature = "heic"))]
pub use win::jpeg;

#[cfg(windows)]
mod win {
    use std::path::Path;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::BitmapEncoder;
    use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{HSTRING, Result};

    /// The longest side of a page: small print can still be read, and no model makes it much smaller.
    const LONG: u32 = 1800;

    pub struct Pages(PdfDocument, usize);

    impl Pages {
        /// Also an error when it has a password and this isn't the one.
        pub fn open(bytes: &[u8], password: Option<&str>) -> Result<Pages> {
            ready();
            let s = InMemoryRandomAccessStream::new()?;
            let w = DataWriter::CreateDataWriter(&s)?;
            w.WriteBytes(bytes)?;
            w.StoreAsync()?.join()?;
            w.DetachStream()?;
            s.Seek(0)?;
            let doc = match password {
                Some(p) => PdfDocument::LoadFromStreamWithPasswordAsync(&s, &HSTRING::from(p))?,
                None => PdfDocument::LoadFromStreamAsync(&s)?,
            }
            .join()?;
            let n = doc.PageCount()? as usize;
            Ok(Pages(doc, n))
        }

        pub fn count(&self) -> usize {
            self.1
        }

        pub fn save(&self, page: usize, to: &Path) -> Result<()> {
            let page = self.0.GetPage(page as u32)?;
            let size = page.Size()?;
            let o = PdfPageRenderOptions::new()?;
            // Only one side, so that the other one follows.
            if size.Width > size.Height {
                o.SetDestinationWidth(LONG)?;
            } else {
                o.SetDestinationHeight(LONG)?;
            }
            o.SetIsIgnoringHighContrast(true)?;
            o.SetBitmapEncoderId(BitmapEncoder::JpegEncoderId()?)?;
            let s = InMemoryRandomAccessStream::new()?;
            page.RenderWithOptionsToStreamAsync(&s, &o)?.join()?;
            std::fs::write(to, bytes(&s)?)?;
            Ok(())
        }
    }

    #[cfg(feature = "heic")]
    pub fn jpeg(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>> {
        use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat};
        ready();
        let s = InMemoryRandomAccessStream::new()?;
        let e = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &s)?.join()?;
        let (kind, alpha) = (BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore);
        e.SetPixelData(kind, alpha, w, h, 96.0, 96.0, rgba)?;
        e.FlushAsync()?.join()?;
        bytes(&s)
    }

    fn bytes(s: &InMemoryRandomAccessStream) -> Result<Vec<u8>> {
        let n = s.Size()? as u32;
        let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
        r.LoadAsync(n)?.join()?;
        let mut all = vec![0; n as usize];
        r.ReadBytes(&mut all)?;
        Ok(all)
    }

    fn ready() {
        // SAFETY: only says how this thread uses COM. An error means that it was already said.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }
}
