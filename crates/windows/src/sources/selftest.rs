use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSIDFromProgID, CoCreateInstance, IDispatch,
};
use windows::core::{PCWSTR, w};

use super::dispatch::{Obj, Val, enter_apartment};

fn create(program: PCWSTR) -> Result<Obj, String> {
    let class = unsafe { CLSIDFromProgID(program) }.map_err(|error| error.to_string())?;
    let dispatch: IDispatch = unsafe { CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| error.to_string())?;
    Ok(Obj(dispatch))
}

#[doc(hidden)]
pub fn com_selftest() -> Result<String, String> {
    let _apartment = enter_apartment()?;
    let files = create(w!("Scripting.FileSystemObject"))?;
    let name = files
        .call("GetFileName", &[Val::Text("C:\\one\\two.txt".into())])?
        .text();
    let folder = files
        .call(
            "GetFolder",
            &[Val::Text(
                std::env::temp_dir().to_string_lossy().into_owned(),
            )],
        )?
        .obj()?;
    let listing = folder.get("Files")?.obj()?;
    let count = listing.get("Count")?.int();
    let table = create(w!("Scripting.Dictionary"))?;
    table.put("CompareMode", Val::Int(1))?;
    table.call("Add", &[Val::Text("Key".into()), Val::Text("value".into())])?;
    let found = table.call("Item", &[Val::Text("KEY".into())])?.text();
    let size = table.get("Count")?.int();
    let exists = table.call("Exists", &[Val::Text("key".into())])?.flag();
    if name == "two.txt" && count.is_some() && found == "value" && size == Some(1) && exists {
        Ok(format!(
            "file name {name}, {count:?} files, dictionary {found}"
        ))
    } else {
        Err(format!(
            "unexpected answers: {name} {count:?} {found} {size:?} {exists}"
        ))
    }
}
