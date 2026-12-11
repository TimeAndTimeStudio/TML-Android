//! `Component.translatable(key, args)` in the current language, as screens
//! build the strings they draw. (The narrator itself is not part of TML.)

/// A translation key and its arguments to text (`Component.translatable`).
pub type Translate<'a> = &'a dyn Fn(&str, &[&str]) -> String;

/// `Component.translatable(key, args)` in the current language.
pub fn translate(key: &str, args: &[&str]) -> String {
    let args: Vec<&dyn std::fmt::Display> =
        args.iter().map(|a| a as &dyn std::fmt::Display).collect();
    crate::lang::tr(key, &args)
}