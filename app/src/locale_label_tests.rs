//! SPEC 4.6: the language pill names a language in that language's own script.
//!
//! A pill that prints a translated phrase such as `locale.followSystem` reads like a
//! menu item and makes the current language ambiguous, which is exactly what a user
//! reported as "the language cannot be chosen".

use crate::i18n::Locale;

#[test]
fn each_locale_names_itself_in_its_own_script() {
    let mut seen: Vec<&'static str> = Vec::new();
    for loc in Locale::ALL {
        let name = loc.native_name();
        assert!(!name.trim().is_empty(), "{} has no native name", loc.code());
        assert_ne!(
            name,
            loc.tr("locale.followSystem").as_str(),
            "{} is labelled with the follow-system phrase instead of its own name",
            loc.code()
        );
        assert!(
            !seen.contains(&name),
            "{} repeats another locale's label: {name}",
            loc.code()
        );
        seen.push(name);
    }
    assert_eq!(
        seen.len(),
        Locale::ALL.len(),
        "every locale needs its own label"
    );
}
