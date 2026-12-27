//! Lossless RGB PDF. Each sheet has its own image size and aspect ratio.
use crate::book::Page;
use flate2::{Compression, write::ZlibEncoder};
use std::io::Write;

#[derive(Default)]
struct Pdf {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl Pdf {
    fn object(&mut self, dict: String, stream: Option<&[u8]>) {
        self.offsets.push(self.bytes.len());
        writeln!(self.bytes, "{} 0 obj", self.offsets.len()).unwrap();
        if let Some(data) = stream {
            writeln!(self.bytes, "<< {dict} /Length {} >>\nstream", data.len()).unwrap();
            self.bytes.extend_from_slice(data);
            self.bytes.extend_from_slice(b"\nendstream\n");
        } else {
            writeln!(self.bytes, "<< {dict} >>").unwrap();
        }
        self.bytes.extend_from_slice(b"endobj\n");
    }
    fn finish(mut self) -> Vec<u8> {
        let xref = self.bytes.len();
        let size = self.offsets.len() + 1;
        writeln!(self.bytes, "xref\n0 {size}\n0000000000 65535 f ").unwrap();
        for off in self.offsets {
            writeln!(self.bytes, "{off:010} 00000 n ").unwrap();
        }
        writeln!(
            self.bytes,
            "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        )
        .unwrap();
        self.bytes
    }
}

pub fn encode(
    pages: &[Page],
    repair: bool,
    options: crate::enhance::Options,
) -> Result<Vec<u8>, String> {
    let mut pdf = Pdf::default();
    pdf.bytes
        .extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    pdf.object("/Type /Catalog /Pages 2 0 R".into(), None);
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R ", 3 + i * 3))
        .collect::<String>();
    pdf.object(
        format!("/Type /Pages /Count {} /Kids [{kids}]", pages.len()),
        None,
    );
    for (i, page) in pages.iter().enumerate() {
        crate::progress(i, pages.len());
        let (img, _, _) = crate::enhance::render(page, false, repair, options)
            .map_err(|e| format!("Page {}. {e}", i + 1))?;
        let (w, h) = img.dimensions();
        // 144 dpi, with a cap for very wide manual layouts.
        let scale = (0.5_f64 / options.scale as f64).min(14000. / w.max(h) as f64);
        let (pw, ph) = (w as f64 * scale, h as f64 * scale);
        let content = 4 + i * 3;
        pdf.object(format!("/Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.4} {ph:.4}] /Resources << /XObject << /Im {} 0 R >> >> /Contents {content} 0 R",content+1),None);
        let commands = format!("q\n{pw:.4} 0 0 {ph:.4} 0 0 cm\n/Im Do\nQ\n");
        pdf.object(String::new(), Some(commands.as_bytes()));
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        let mut line = Vec::with_capacity(w as usize * 3);
        for row in img.rows() {
            line.clear();
            for pixel in row {
                line.extend_from_slice(&pixel.0[..3]);
            }
            encoder.write_all(&line).map_err(|e| e.to_string())?;
        }
        let compressed = encoder.finish().map_err(|e| e.to_string())?;
        pdf.object(format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode"),Some(&compressed));
    }
    Ok(pdf.finish())
}
