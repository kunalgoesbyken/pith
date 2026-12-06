use windows::Win32::Globalization::LOCALE_USER_DEFAULT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSIDFromProgID, COINIT_APARTMENTTHREADED, CoCreateInstance,
    CoInitializeEx, CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
    DISPATCH_PROPERTYPUT, DISPPARAMS, IDispatch,
};
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::Variant::{
    VARIANT, VT_BOOL, VT_BSTR, VT_DATE, VT_DISPATCH, VT_I2, VT_I4,
};
use windows::core::{GUID, HSTRING, PCWSTR, w};

pub struct Apartment;

impl Apartment {
    pub fn enter() -> Result<Self, String> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|error| error.to_string())?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

#[derive(Clone)]
pub struct Obj(pub IDispatch);

pub enum Val {
    None,
    Int(i32),
    Text(String),
    Flag(bool),
    Date(f64),
    Obj(Obj),
}

impl Val {
    pub fn obj(self) -> Result<Obj, String> {
        match self {
            Self::Obj(obj) => Ok(obj),
            _ => Err("The answer was not an object.".to_string()),
        }
    }

    pub fn int(&self) -> Option<i32> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            _ => String::new(),
        }
    }

    pub fn flag(&self) -> bool {
        matches!(self, Self::Flag(true))
    }

    pub fn date(&self) -> Option<f64> {
        match self {
            Self::Date(value) => Some(*value),
            _ => None,
        }
    }

    fn variant(&self) -> VARIANT {
        match self {
            Self::Int(value) => VARIANT::from(*value),
            Self::Text(text) => VARIANT::from(text.as_str()),
            Self::Flag(value) => VARIANT::from(*value),
            Self::None | Self::Date(_) | Self::Obj(_) => VARIANT::default(),
        }
    }
}

fn read(variant: &VARIANT) -> Val {
    unsafe {
        let inner = &variant.Anonymous.Anonymous;
        match inner.vt {
            VT_I4 => Val::Int(inner.Anonymous.lVal),
            VT_I2 => Val::Int(i32::from(inner.Anonymous.iVal)),
            VT_BSTR => Val::Text(inner.Anonymous.bstrVal.to_string()),
            VT_BOOL => Val::Flag(inner.Anonymous.boolVal.0 != 0),
            VT_DATE => Val::Date(inner.Anonymous.date),
            VT_DISPATCH => match &*inner.Anonymous.pdispVal {
                Some(dispatch) => Val::Obj(Obj(dispatch.clone())),
                None => Val::None,
            },
            _ => Val::None,
        }
    }
}

impl Obj {
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: &[Val]) -> Result<Val, String> {
        let wide = HSTRING::from(name);
        let names = [PCWSTR(wide.as_ptr())];
        let mut id = 0i32;
        unsafe {
            self.0.GetIDsOfNames(
                &GUID::zeroed(),
                names.as_ptr(),
                1,
                LOCALE_USER_DEFAULT,
                &mut id,
            )
        }
        .map_err(|error| format!("{name}: {error}"))?;
        let mut variants: Vec<VARIANT> = args.iter().rev().map(Val::variant).collect();
        let mut put = DISPID_PROPERTYPUT;
        let named = flags == DISPATCH_PROPERTYPUT;
        let params = DISPPARAMS {
            rgvarg: variants.as_mut_ptr(),
            rgdispidNamedArgs: if named {
                &mut put
            } else {
                std::ptr::null_mut()
            },
            cArgs: variants.len() as u32,
            cNamedArgs: u32::from(named),
        };
        let mut result = VARIANT::default();
        unsafe {
            self.0.Invoke(
                id,
                &GUID::zeroed(),
                LOCALE_USER_DEFAULT,
                flags,
                &params,
                Some(&mut result),
                None,
                None,
            )
        }
        .map_err(|error| format!("{name}: {error}"))?;
        Ok(read(&result))
    }

    pub fn get(&self, name: &str) -> Result<Val, String> {
        self.invoke(name, DISPATCH_PROPERTYGET, &[])
    }

    pub fn call(&self, name: &str, args: &[Val]) -> Result<Val, String> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
    }

    pub fn put(&self, name: &str, value: Val) -> Result<(), String> {
        self.invoke(name, DISPATCH_PROPERTYPUT, &[value])
            .map(|_| ())
    }
}

pub fn create(program: PCWSTR) -> Result<Obj, String> {
    let class = unsafe { CLSIDFromProgID(program) }.map_err(|error| error.to_string())?;
    let dispatch: IDispatch = unsafe { CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| error.to_string())?;
    Ok(Obj(dispatch))
}

#[doc(hidden)]
pub fn com_selftest() -> Result<String, String> {
    let _apartment = Apartment::enter()?;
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
