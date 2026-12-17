//! Asks macOS whether this process may control other apps.

use std::{
    ffi::{c_char, c_void, CStr},
    sync::OnceLock,
};

use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};

/// The target that stands for every app: `kAXTrustedCheckTargetAllApplications`.
pub const ALL_APPLICATIONS: &str = "*";

/// `RTLD_DEFAULT` on macOS: search every image the process has loaded.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrustedWithOptions(options: Option<&CFDictionary>) -> bool;
    static kAXTrustedCheckOptionPrompt: &'static CFString;
}

extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// `kAXTrustedCheckOptionTargetBundleIdentifier`, added in macOS 27.3. It is
/// looked up at run time because the SDKs that build this crate may predate
/// it. `None` before macOS 27.3.
fn target_option_key() -> Option<&'static CFString> {
    static ADDRESS: OnceLock<Option<usize>> = OnceLock::new();
    let address = (*ADDRESS.get_or_init(|| {
        let name: &CStr = c"kAXTrustedCheckOptionTargetBundleIdentifier";
        // SAFETY: `name` is a C string that outlives the call.
        let symbol = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
        if symbol.is_null() {
            return None;
        }
        // SAFETY: the symbol is a global `CFStringRef`.
        let key = unsafe { *(symbol as *const *const CFString) };
        (!key.is_null()).then_some(key as usize)
    }))?;
    // SAFETY: the address is not null, and the framework never releases the
    // string there.
    Some(unsafe { &*(address as *const CFString) })
}

/// Whether this process may control `target`, a bundle identifier or
/// [`ALL_APPLICATIONS`].
///
/// On macOS 27.3 a check without a target answers true as soon as the user
/// allowed any one app with "Choose Apps", so a host that needs a specific
/// app must name it. Before macOS 27.3 the target is ignored.
///
/// With `prompt`, macOS registers the request. Before macOS 27.3 that shows a
/// dialog. From macOS 27.3 it only lists the app under "Recently Requested".
pub fn is_trusted(prompt: bool, target: Option<&str>) -> bool {
    // SAFETY: a constant string of ApplicationServices.
    let prompt_key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let prompt_value = CFBoolean::new(prompt);

    let mut keys: Vec<&CFString> = vec![prompt_key];
    let mut values: Vec<&CFType> = vec![prompt_value];
    let target_value: Option<CFRetained<CFString>> = target.map(CFString::from_str);
    if let (Some(key), Some(value)) = (target_option_key(), target_value.as_deref()) {
        keys.push(key);
        values.push(value);
    }

    let options = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
    // SAFETY: the options are a dictionary with the types the keys ask for.
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}
