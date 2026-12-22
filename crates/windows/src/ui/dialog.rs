use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use pith_core::log;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IBindCtx,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PICKFOLDERS, FileOpenDialog,
    FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
};
use windows::core::{HRESULT, PCWSTR};

use crate::host::wide::wide;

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

const MODEL_FILE_LABEL: &str = "Model files";
const MODEL_FILE_PATTERN: &str = "*.gguf";

pub struct FileKind<'a> {
    pub label: &'a str,
    pub pattern: &'a str,
}

pub struct SaveAs<'a> {
    pub title: &'a str,
    pub kind: FileKind<'a>,
    pub name: &'a str,
    pub extension: &'a str,
}

fn folder_item(folder: &Path) -> Option<IShellItem> {
    let text = wide(&folder.to_string_lossy());
    unsafe { SHCreateItemFromParsingName(PCWSTR(text.as_ptr()), None::<&IBindCtx>) }.ok()
}

fn set_kind(dialog: &IFileDialog, kind: &FileKind) -> windows::core::Result<()> {
    let (label, pattern) = (wide(kind.label), wide(kind.pattern));
    let spec = COMDLG_FILTERSPEC {
        pszName: PCWSTR(label.as_ptr()),
        pszSpec: PCWSTR(pattern.as_ptr()),
    };
    unsafe { dialog.SetFileTypes(&[spec]) }
}

fn answer(owner: HWND, dialog: &IFileDialog) -> windows::core::Result<Option<PathBuf>> {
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
        set_kind(&dialog, &kind)?;
    }
    if let Some(folder) = start.and_then(folder_item) {
        let _ = unsafe { dialog.SetFolder(&folder) };
    }
    answer(owner, &dialog)
}

fn show_save(owner: HWND, save: SaveAs) -> windows::core::Result<Option<PathBuf>> {
    let dialog: IFileSaveDialog =
        unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) }?;
    let options = unsafe { dialog.GetOptions() }?
        | FOS_FORCEFILESYSTEM
        | FOS_NOCHANGEDIR
        | FOS_OVERWRITEPROMPT;
    unsafe { dialog.SetOptions(options) }?;
    set_kind(&dialog, &save.kind)?;
    let (title, name, extension) = (wide(save.title), wide(save.name), wide(save.extension));
    unsafe {
        dialog.SetTitle(PCWSTR(title.as_ptr()))?;
        dialog.SetFileName(PCWSTR(name.as_ptr()))?;
        dialog.SetDefaultExtension(PCWSTR(extension.as_ptr()))?;
    }
    answer(owner, &dialog)
}

fn choose(show: impl FnOnce() -> windows::core::Result<Option<PathBuf>>) -> Option<PathBuf> {
    let _apartment = crate::host::com::Apartment::single_threaded().ok();
    let chosen = show();
    chosen.unwrap_or_else(|error| {
        log(&format!("file dialog failed: {error}"));
        None
    })
}

pub fn choose_folder(owner: HWND, start: &Path) -> Option<PathBuf> {
    choose(|| show(owner, None, Some(start)))
}

pub fn choose_file(owner: HWND, kind: FileKind) -> Option<PathBuf> {
    choose(|| show(owner, Some(kind), None))
}

pub fn choose_model_file(owner: HWND) -> Option<PathBuf> {
    choose_file(
        owner,
        FileKind {
            label: MODEL_FILE_LABEL,
            pattern: MODEL_FILE_PATTERN,
        },
    )
}

pub fn choose_save_path(owner: HWND, save: SaveAs) -> Option<PathBuf> {
    choose(|| show_save(owner, save))
}
