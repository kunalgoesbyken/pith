use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use pith_core::log;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IBindCtx,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
};
use windows::core::{HRESULT, PCWSTR};

use crate::system::wide::wide;

pub fn confirm_warning(owner: Option<HWND>, title: PCWSTR, text: PCWSTR) -> bool {
    let answer = unsafe {
        MessageBoxW(
            owner,
            text,
            title,
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    answer == IDYES
}

pub struct FileKind<'a> {
    pub label: &'a str,
    pub pattern: &'a str,
}

fn folder_item(folder: &Path) -> Option<IShellItem> {
    let text = wide(&folder.to_string_lossy());
    unsafe { SHCreateItemFromParsingName(PCWSTR(text.as_ptr()), None::<&IBindCtx>) }.ok()
}

fn show(
    owner: HWND,
    kind: Option<FileKind>,
    start: Option<&Path>,
) -> windows::core::Result<Option<PathBuf>> {
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }?;
    let mut options = unsafe { dialog.GetOptions() }? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
    if kind.is_none() {
        options |= FOS_PICKFOLDERS;
    }
    unsafe { dialog.SetOptions(options) }?;
    if let Some(kind) = kind {
        let (label, pattern) = (wide(kind.label), wide(kind.pattern));
        let spec = COMDLG_FILTERSPEC {
            pszName: PCWSTR(label.as_ptr()),
            pszSpec: PCWSTR(pattern.as_ptr()),
        };
        unsafe { dialog.SetFileTypes(&[spec]) }?;
    }
    if let Some(folder) = start.and_then(folder_item) {
        let _ = unsafe { dialog.SetFolder(&folder) };
    }
    match unsafe { dialog.Show(Some(owner)) } {
        Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
        shown => shown?,
    }
    let item = unsafe { dialog.GetResult() }?;
    let name = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }?;
    let path = PathBuf::from(OsString::from_wide(unsafe { name.as_wide() }));
    unsafe { CoTaskMemFree(Some(name.0.cast())) };
    Ok(Some(path))
}

fn choose(owner: HWND, kind: Option<FileKind>, start: Option<&Path>) -> Option<PathBuf> {
    let initialised = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let chosen = show(owner, kind, start);
    if initialised {
        unsafe { CoUninitialize() };
    }
    chosen.unwrap_or_else(|error| {
        log(&format!("file dialog failed: {error}"));
        None
    })
}

pub fn choose_folder(owner: HWND, start: &Path) -> Option<PathBuf> {
    choose(owner, None, Some(start))
}

pub fn choose_file(owner: HWND, kind: FileKind) -> Option<PathBuf> {
    choose(owner, Some(kind), None)
}
