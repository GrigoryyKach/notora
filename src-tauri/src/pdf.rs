//! Export to PDF.
//!
//! Windows: the web view's own `PrintToPdf` (WebView2, the same engine as Edge's "Save as PDF"): vector text with real
//! fonts, selectable and searchable, and the page layout of the browser's print engine. The frontend puts the document in a
//! print layout, this command prints the page. Linux: WebKitGTK printing is not wired up yet (see the README).

use lopdf::Document;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PdfOptions {
    /// Paper width and height in inches, already turned for the orientation.
    pub width_in: f64,
    pub height_in: f64,
    /// Margins in inches: top, right, bottom, left.
    pub margins_in: [f64; 4],
    /// 1.0 is 100 %.
    pub scale: f64,
}

fn check_target(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.is_absolute() || !path.to_ascii_lowercase().ends_with(".pdf") {
        return Err("invalid".into());
    }
    match p.parent() {
        Some(d) if d.is_dir() => Ok(()),
        _ => Err("invalid".into()),
    }
}

#[cfg(windows)]
#[tauri::command]
pub async fn pdf_export(window: tauri::WebviewWindow, path: String, opts: PdfOptions) -> Result<(), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, ICoreWebView2_7, ICoreWebView2Environment6, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows::core::{Interface, HSTRING};
    check_target(&path)?;
    let _ = std::fs::remove_file(&path);
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let tx2 = tx.clone();
    let target = path.clone();
    window
        .with_webview(move |wv| {
            let run = || -> Result<(), String> {
                unsafe {
                    let core = wv.controller().CoreWebView2().map_err(|e| e.to_string())?;
                    let env = core.cast::<ICoreWebView2_2>().and_then(|c| c.Environment()).map_err(|e| e.to_string())?;
                    let env6: ICoreWebView2Environment6 = env.cast().map_err(|e| e.to_string())?;
                    let settings = env6.CreatePrintSettings().map_err(|e| e.to_string())?;
                    settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT).map_err(|e| e.to_string())?;
                    settings.SetScaleFactor(opts.scale.clamp(0.1, 2.0)).map_err(|e| e.to_string())?;
                    settings.SetPageWidth(opts.width_in).map_err(|e| e.to_string())?;
                    settings.SetPageHeight(opts.height_in).map_err(|e| e.to_string())?;
                    settings.SetMarginTop(opts.margins_in[0]).map_err(|e| e.to_string())?;
                    settings.SetMarginRight(opts.margins_in[1]).map_err(|e| e.to_string())?;
                    settings.SetMarginBottom(opts.margins_in[2]).map_err(|e| e.to_string())?;
                    settings.SetMarginLeft(opts.margins_in[3]).map_err(|e| e.to_string())?;
                    settings.SetShouldPrintBackgrounds(true).map_err(|e| e.to_string())?;
                    settings.SetShouldPrintHeaderAndFooter(false).map_err(|e| e.to_string())?;
                    let core7: ICoreWebView2_7 = core.cast().map_err(|e| e.to_string())?;
                    let done = tx2.clone();
                    let handler = PrintToPdfCompletedHandler::create(Box::new(move |err, ok| {
                        let _ = done.send(match err {
                            Ok(()) if ok => Ok(()),
                            Ok(()) => Err("print_failed".to_string()),
                            Err(e) => Err(e.to_string()),
                        });
                        Ok(())
                    }));
                    core7.PrintToPdf(&HSTRING::from(target.as_str()), &settings, &handler).map_err(|e| e.to_string())?;
                }
                Ok(())
            };
            if let Err(e) = run() {
                let _ = tx.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())?;
    // The print runs on the web view's thread; wait for it without blocking the runtime.
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(600)).map_err(|_| "timeout".to_string())?)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn pdf_export(_window: tauri::WebviewWindow, path: String, _opts: PdfOptions) -> Result<(), String> {
    check_target(&path)?;
    Err("pdf_unsupported".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfInfo {
    pub pages: usize,
    pub bytes: u64,
    /// The first few hundred characters of text that could be extracted from the first pages.
    pub text: String,
    /// The end of the text of the last page: a long note must reach its last line.
    pub last_text: String,
}

/// Page count and a sample of the text of a PDF (the self-test uses it on the file it just wrote).
#[tauri::command]
pub fn pdf_info(path: String) -> Result<PdfInfo, String> {
    check_target(&path)?;
    let doc = Document::load(&path).map_err(|e| e.to_string())?;
    let pages = doc.get_pages();
    let nums: Vec<u32> = pages.keys().copied().take(3).collect();
    let text = doc.extract_text(&nums).unwrap_or_default();
    let last = pages.keys().copied().last().map(|n| doc.extract_text(&[n]).unwrap_or_default()).unwrap_or_default();
    let tail: Vec<char> = last.chars().rev().take(300).collect();
    Ok(PdfInfo { pages: pages.len(), bytes: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0), text: text.chars().take(600).collect(), last_text: tail.into_iter().rev().collect() })
}
