//! Export of the current page to PDF through WebView2 PrintToPdf (silent, no print dialog).
//!
//! The frontend puts the page in export mode (body class `pdf-export`, layout fixed at
//! `EXPORT_WIDTH_PX` CSS px) before calling `export_pdf`, so the print layout has the same
//! width as the laid out charts and nothing reflows.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Layout width of the export mode in CSS px (keep in sync with `.pdf-export` in App.css).
pub const EXPORT_WIDTH_PX: f64 = 1280.0;
/// Long side of the page in inches: the export width at 96 px per inch, scale 1.
pub const PAGE_LONG_IN: f64 = EXPORT_WIDTH_PX / 96.0;
/// Short side: A4 proportion (1 : sqrt 2), landscape.
pub const PAGE_SHORT_IN: f64 = PAGE_LONG_IN / std::f64::consts::SQRT_2;

/// Paths written by `export_pdf` and `export_md` in this run: `open_file` opens only these.
static EXPORTED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

pub fn remember(p: &Path) {
    let mut g = EXPORTED.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashSet::new).insert(p.to_path_buf());
}

pub fn was_exported(p: &Path) -> bool {
    let g = EXPORTED.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|s| s.contains(p))
}

/// Absolute path ending in .pdf, inside an existing folder, without control characters.
pub fn validate_path(raw: &str) -> Result<PathBuf, String> {
    crate::export::validate_path(raw, "pdf")
}

/// Starts PrintToPdf on the UI thread; the result arrives on `done`.
#[cfg(windows)]
pub fn print(
    wv: tauri::webview::PlatformWebview,
    path: &Path,
    done: std::sync::mpsc::Sender<Result<(), String>>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment6, ICoreWebView2_7, COREWEBVIEW2_PRINT_ORIENTATION_LANDSCAPE,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows::core::{Interface, HSTRING};

    let start = || -> windows::core::Result<()> {
        let core = unsafe { wv.controller().CoreWebView2()? };
        let core7: ICoreWebView2_7 = core.cast()?;
        let env6: ICoreWebView2Environment6 = wv.environment().cast()?;
        let settings = unsafe { env6.CreatePrintSettings()? };
        unsafe {
            settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_LANDSCAPE)?;
            // Sizes are given in portrait terms; landscape turns the long side horizontal.
            settings.SetPageWidth(PAGE_SHORT_IN)?;
            settings.SetPageHeight(PAGE_LONG_IN)?;
            settings.SetScaleFactor(1.0)?;
            // No paper margin: the dark background is full bleed, the report pads itself.
            settings.SetMarginTop(0.0)?;
            settings.SetMarginBottom(0.0)?;
            settings.SetMarginLeft(0.0)?;
            settings.SetMarginRight(0.0)?;
            settings.SetShouldPrintBackgrounds(true)?;
            settings.SetShouldPrintHeaderAndFooter(false)?;
            settings.SetShouldPrintSelectionOnly(false)?;
        }
        let tx = done.clone();
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |hr, ok| {
            let r = match hr {
                Err(e) => Err(format!("WebView2 não gerou o PDF: {e}")),
                Ok(()) if !ok => Err("WebView2 não gerou o PDF (arquivo em uso ou pasta sem permissão?).".into()),
                Ok(()) => Ok(()),
            };
            let _ = tx.send(r);
            Ok(())
        }));
        let p = HSTRING::from(path.as_os_str());
        unsafe { core7.PrintToPdf(&p, &settings, &handler) }
    };
    if let Err(e) = start() {
        let _ = done.send(Err(format!("PrintToPdf indisponível neste WebView2: {e}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_is_landscape_a4_ratio_at_export_width() {
        assert!((PAGE_LONG_IN * 96.0 - EXPORT_WIDTH_PX).abs() < 1e-9);
        assert!((PAGE_LONG_IN / PAGE_SHORT_IN - 2f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn path_rules() {
        let tmp = std::env::temp_dir();
        let ok = tmp.join("relatorio.PDF");
        assert_eq!(validate_path(ok.to_str().unwrap()).unwrap(), ok);
        assert!(validate_path("relatorio.pdf").is_err(), "relative");
        assert!(validate_path(tmp.join("relatorio.txt").to_str().unwrap()).is_err(), "extension");
        assert!(validate_path(tmp.join(".pdf").to_str().unwrap()).is_err(), "no name");
        assert!(validate_path(tmp.join("nao-existe-xyz").join("a.pdf").to_str().unwrap()).is_err(), "folder");
        assert!(validate_path(&format!("{}\n", tmp.join("a.pdf").display())).is_ok(), "trimmed");
        assert!(validate_path(&format!("{}\u{7}x.pdf", tmp.display())).is_err(), "control");
        assert!(validate_path("").is_err());
    }

    #[test]
    fn open_only_exported() {
        let p = std::env::temp_dir().join("shieldsix-remember-test.pdf");
        assert!(!was_exported(&p));
        remember(&p);
        assert!(was_exported(&p));
    }
}
