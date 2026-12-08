//! HRESULT / `WasapiError` to `AudioError` mapping.

use copilot_audio_core::AudioError;
use wasapi::WasapiError;

const AUDCLNT_E_NOT_INITIALIZED: u32 = 0x8889_0001;
const AUDCLNT_E_DEVICE_INVALIDATED: u32 = 0x8889_0004;
const AUDCLNT_E_UNSUPPORTED_FORMAT: u32 = 0x8889_0008;
const AUDCLNT_E_DEVICE_IN_USE: u32 = 0x8889_000A;
const AUDCLNT_E_SERVICE_NOT_RUNNING: u32 = 0x8889_0010;
const AUDCLNT_E_RESOURCES_INVALIDATED: u32 = 0x8889_0026;
const E_ACCESSDENIED: u32 = 0x8007_0005;
const E_NOTFOUND: u32 = 0x8007_0490;

/// Maps a raw HRESULT value to an `AudioError`.
pub fn map_hresult(code: i32) -> AudioError {
    let code = code as u32;
    match code {
        E_NOTFOUND => AudioError::DeviceNotFound(hex(code)),
        AUDCLNT_E_DEVICE_INVALIDATED
        | AUDCLNT_E_RESOURCES_INVALIDATED
        | AUDCLNT_E_SERVICE_NOT_RUNNING
        | AUDCLNT_E_DEVICE_IN_USE
        | E_ACCESSDENIED => AudioError::DeviceUnavailable(hex(code)),
        AUDCLNT_E_UNSUPPORTED_FORMAT => AudioError::UnsupportedFormat(hex(code)),
        AUDCLNT_E_NOT_INITIALIZED => AudioError::InvalidState(hex(code)),
        _ => AudioError::Backend(hex(code)),
    }
}

/// Maps an error from the `wasapi` crate.
pub fn map_wasapi_error(error: &WasapiError) -> AudioError {
    match error {
        WasapiError::Windows(e) => match map_hresult(e.code().0) {
            // Keep the human readable message for unclassified failures.
            AudioError::Backend(code) => AudioError::Backend(format!("{code}: {e}")),
            other => other,
        },
        WasapiError::DeviceNotFound(name) => AudioError::DeviceNotFound(name.clone()),
        WasapiError::UnsupportedFormat | WasapiError::UnsupportedSubformat(_) => {
            AudioError::UnsupportedFormat(error.to_string())
        }
        WasapiError::ClientNotInit => AudioError::InvalidState(error.to_string()),
        other => AudioError::Backend(other.to_string()),
    }
}

fn hex(code: u32) -> String {
    format!("HRESULT 0x{code:08X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalidated_device_is_unavailable() {
        assert!(matches!(
            map_hresult(0x8889_0004_u32 as i32),
            AudioError::DeviceUnavailable(_)
        ));
        assert!(matches!(
            map_hresult(0x8889_0026_u32 as i32),
            AudioError::DeviceUnavailable(_)
        ));
    }

    #[test]
    fn element_not_found_is_device_not_found() {
        assert!(matches!(
            map_hresult(0x8007_0490_u32 as i32),
            AudioError::DeviceNotFound(_)
        ));
    }

    #[test]
    fn unsupported_format_is_mapped() {
        assert!(matches!(
            map_hresult(0x8889_0008_u32 as i32),
            AudioError::UnsupportedFormat(_)
        ));
    }

    #[test]
    fn unknown_hresult_is_backend_error_with_code() {
        match map_hresult(0x8000_4005_u32 as i32) {
            AudioError::Backend(msg) => assert!(msg.contains("0x80004005")),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn wasapi_error_variants_are_mapped() {
        assert!(matches!(
            map_wasapi_error(&WasapiError::UnsupportedFormat),
            AudioError::UnsupportedFormat(_)
        ));
        assert!(matches!(
            map_wasapi_error(&WasapiError::DeviceNotFound("x".into())),
            AudioError::DeviceNotFound(_)
        ));
        assert!(matches!(
            map_wasapi_error(&WasapiError::EventTimeout),
            AudioError::Backend(_)
        ));
    }
}
