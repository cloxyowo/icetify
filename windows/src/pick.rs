//! Windows' own dialog for choosing a file.
use std::path::PathBuf;
use windows::{core::{w, Interface}, Win32::{Foundation::HWND, System::Com::*, UI::Shell::{Common::COMDLG_FILTERSPEC, *}}};

/// Asks where a backup should go or which one to read. Blocks until the dialog is closed, so not on the thread of the window.
pub fn backup(owner: isize, save: bool) -> Option<PathBuf> {
    #[cfg(feature = "driver")] if let Some(file) = std::env::var_os("ICETIFY_FILE") { return Some(file.into()) }
    // SAFETY: plain COM calls on a thread of their own; the text Windows hands over is freed after it was copied
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok().ok()?;
        let ask = || -> windows::core::Result<PathBuf> {
            let dialog: IFileDialog = if save { CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.cast()? }
                else { CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.cast()? };
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Icetify backup"), pszSpec: w!("*.json") }])?;
            dialog.SetDefaultExtension(w!("json"))?;
            if save { dialog.SetFileName(w!("Icetify backup.json"))? }
            dialog.Show(Some(HWND(owner as _)))?;
            let text = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = text.to_string();
            CoTaskMemFree(Some(text.0 as _));
            Ok(PathBuf::from(path?))
        };
        let path = ask().ok();
        CoUninitialize();
        path
    }
}
