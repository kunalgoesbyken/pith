use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};

pub(crate) const MARK: i64 = 0x5049_5448;
const CHUNK_UNITS: usize = 16;
const NO_KEY: u16 = 0;

pub(crate) fn is_marked(event: &CGEvent) -> bool {
    CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData) == MARK
}

pub(crate) fn is_down(keycode: u32) -> bool {
    CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, keycode as u16)
}

fn source() -> Option<objc2_core_foundation::CFRetained<CGEventSource>> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
}

fn post(event: &CGEvent, flags: u64) {
    CGEvent::set_flags(Some(event), CGEventFlags(flags));
    CGEvent::set_integer_value_field(Some(event), CGEventField::EventSourceUserData, MARK);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
}

pub(crate) fn press(keycode: u32, flags: u64) -> Result<(), String> {
    let source = source();
    for down in [true, false] {
        let event = CGEvent::new_keyboard_event(source.as_deref(), keycode as u16, down)
            .ok_or("a key event could not be created")?;
        post(&event, flags);
    }
    Ok(())
}

fn unit_chunks(text: &str) -> Vec<Vec<u16>> {
    let mut chunks: Vec<Vec<u16>> = Vec::new();
    let mut units = [0u16; 2];
    for c in text.chars() {
        let encoded = c.encode_utf16(&mut units);
        match chunks.last_mut() {
            Some(last) if last.len() + encoded.len() <= CHUNK_UNITS => {
                last.extend_from_slice(encoded)
            }
            _ => chunks.push(encoded.to_vec()),
        }
    }
    chunks
}

pub(crate) fn type_text(text: &str) -> Result<(), String> {
    if text.chars().any(char::is_control) {
        return Err("text with a line break or a tab cannot be typed key by key".into());
    }
    let source = source();
    for chunk in unit_chunks(text) {
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(source.as_deref(), NO_KEY, down)
                .ok_or("a key event could not be created")?;
            unsafe {
                CGEvent::keyboard_set_unicode_string(
                    Some(&event),
                    chunk.len() as u64,
                    chunk.as_ptr(),
                )
            };
            post(&event, 0);
        }
    }
    Ok(())
}
