use windows::Win32::System::Com::{
    COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
};
use windows::core::Result;

pub struct Apartment;

impl Apartment {
    pub fn multithreaded() -> Result<Self> {
        Self::enter(COINIT_MULTITHREADED)
    }

    pub fn single_threaded() -> Result<Self> {
        Self::enter(COINIT_APARTMENTTHREADED)
    }

    fn enter(model: COINIT) -> Result<Self> {
        unsafe { CoInitializeEx(None, model) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
