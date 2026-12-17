//! Reads the labels System Settings' Privacy & Security extension shows.

use std::collections::HashMap;

use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSLocale, NSObject, NSString, NSURL};

use crate::text::Labels;

const LOCTABLE: &str = "/System/Library/ExtensionKit/Extensions/SecurityPrivacyExtension.appex/Contents/Resources/Localizable.loctable";

/// The labels in the language System Settings runs in, which follows the
/// user's preferred languages. Missing labels fall back to English.
///
/// System Settings can be set to its own language in Language & Region; that
/// override is not read here.
pub fn load() -> Labels {
    Labels::new(read().unwrap_or_default())
}

fn read() -> Option<HashMap<String, String>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(LOCTABLE));
    // A loctable is a property list keyed by locale, each holding a strings table.
    let table: Retained<NSDictionary<NSString, NSObject>> =
        // SAFETY: a loctable's keys are strings, and each value is downcast
        // before use.
        unsafe { NSDictionary::dictionaryWithContentsOfURL_error(&url) }.ok()?;

    let locales = table.allKeys();
    let preferred = NSLocale::preferredLanguages();
    let chosen = NSBundle::preferredLocalizationsFromArray_forPreferences(
        &NSArray::from_retained_slice(&locales.to_vec()),
        Some(&preferred),
    );
    let locale = chosen.firstObject()?;
    let strings = table.objectForKey(&locale)?;
    let strings = strings.downcast::<NSDictionary>().ok()?;

    let mut labels = HashMap::new();
    for key in strings.allKeys() {
        let Some(value) = strings.objectForKey(&key) else {
            continue;
        };
        let Ok(key) = key.downcast::<NSString>() else {
            continue;
        };
        // Plural rules are dictionaries; the guide only uses plain strings.
        if let Ok(value) = value.downcast::<NSString>() {
            labels.insert(key.to_string(), value.to_string());
        }
    }
    Some(labels)
}
