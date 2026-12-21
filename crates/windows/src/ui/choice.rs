use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, IRawElementProviderSimple_Impl, ISelectionItemProvider,
    ISelectionItemProvider_Impl, IToggleProvider, IToggleProvider_Impl, ProviderOptions,
    ProviderOptions_ServerSideProvider, ToggleState, ToggleState_Off, ToggleState_On,
    UIA_CheckBoxControlTypeId, UIA_ControlTypePropertyId, UIA_E_INVALIDOPERATION,
    UIA_IsKeyboardFocusablePropertyId, UIA_NamePropertyId, UIA_PATTERN_ID, UIA_PROPERTY_ID,
    UIA_RadioButtonControlTypeId, UIA_SelectionItemPatternId, UIA_TogglePatternId,
    UiaHostProviderFromHwnd, UiaReturnRawElementProvider,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, BM_GETCHECK, GetWindowTextLengthW, GetWindowTextW, PostMessageW, SendMessageW,
};
use windows::core::{
    BOOL, BSTR, Error, HRESULT, IUnknown, IUnknownImpl, Interface, Result, implement,
};

use super::skin::Kind;

fn unsupported() -> Error {
    Error::from_hresult(HRESULT(UIA_E_INVALIDOPERATION as i32))
}

#[implement(IRawElementProviderSimple, IToggleProvider, ISelectionItemProvider)]
struct Choice {
    window: isize,
    kind: Kind,
}

impl Choice {
    fn hwnd(&self) -> HWND {
        HWND(self.window as _)
    }

    fn checked(&self) -> bool {
        unsafe { SendMessageW(self.hwnd(), BM_GETCHECK, None, None) }.0 != 0
    }

    fn click(&self) -> Result<()> {
        unsafe { PostMessageW(Some(self.hwnd()), BM_CLICK, WPARAM(0), LPARAM(0)) }
    }

    fn name(&self) -> String {
        let length = unsafe { GetWindowTextLengthW(self.hwnd()) }.max(0) as usize;
        let mut text = vec![0u16; length + 1];
        let copied = unsafe { GetWindowTextW(self.hwnd(), &mut text) }.max(0) as usize;
        String::from_utf16_lossy(&text[..copied]).replace("&&", "&")
    }
}

impl IRawElementProviderSimple_Impl for Choice_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        match (self.kind, pattern) {
            (Kind::Check, id) if id == UIA_TogglePatternId => {
                self.to_interface::<IToggleProvider>().cast()
            }
            (Kind::Radio, id) if id == UIA_SelectionItemPatternId => {
                self.to_interface::<ISelectionItemProvider>().cast()
            }
            _ => Err(Error::empty()),
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        match property {
            id if id == UIA_ControlTypePropertyId => Ok(VARIANT::from(match self.kind {
                Kind::Check => UIA_CheckBoxControlTypeId.0,
                Kind::Radio => UIA_RadioButtonControlTypeId.0,
            })),
            id if id == UIA_NamePropertyId => Ok(VARIANT::from(BSTR::from(self.name()))),
            id if id == UIA_IsKeyboardFocusablePropertyId => Ok(VARIANT::from(true)),
            _ => Ok(VARIANT::default()),
        }
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.hwnd()) }
    }
}

impl IToggleProvider_Impl for Choice_Impl {
    fn Toggle(&self) -> Result<()> {
        self.click()
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.checked() {
            ToggleState_On
        } else {
            ToggleState_Off
        })
    }
}

impl ISelectionItemProvider_Impl for Choice_Impl {
    fn Select(&self) -> Result<()> {
        if self.checked() {
            return Ok(());
        }
        self.click()
    }

    fn AddToSelection(&self) -> Result<()> {
        Err(unsupported())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(unsupported())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        Ok(BOOL::from(self.checked()))
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Err(Error::empty())
    }
}

pub fn provider_for(
    hwnd: HWND,
    kind: Kind,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    let provider: IRawElementProviderSimple = Choice {
        window: hwnd.0 as isize,
        kind,
    }
    .into();
    unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &provider) }
}
