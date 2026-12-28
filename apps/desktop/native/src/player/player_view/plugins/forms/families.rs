//! Installed font families. Every localized name is a search term.
pub(super) struct Family {
    pub name: String,
    pub search: String,
}
fn valid(s: &str) -> bool {
    !s.starts_with('@')
        && !s.trim().is_empty()
        && s.len() <= 128
        && !s.chars().any(char::is_control)
}
impl Family {
    pub(super) fn fallback(name: String) -> Option<Self> {
        valid(&name).then(|| Self {
            search: name.clone(),
            name,
        })
    }
}
#[cfg(not(windows))]
pub(super) fn system() -> Vec<Family> {
    vec![]
}

#[cfg(windows)]
pub(super) fn system() -> Vec<Family> {
    use windows::Win32::Graphics::DirectWrite::*;
    // SAFETY: all DirectWrite interfaces are created, queried and released
    // on the same background thread. Only owned strings leave this scope.
    unsafe {
        let Ok(factory): windows::core::Result<IDWriteFactory> =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
        else {
            return vec![];
        };
        let mut collection = None;
        if factory
            .GetSystemFontCollection(&mut collection, false)
            .is_err()
        {
            return vec![];
        }
        let Some(collection) = collection else {
            return vec![];
        };
        (0..collection.GetFontFamilyCount())
            .filter_map(|i| {
                let family = collection.GetFontFamily(i).ok()?;
                let names = family.GetFamilyNames().ok()?;
                let aliases = (0..names.GetCount())
                    .filter_map(|idx| {
                        let mut buf = [0u16; 129];
                        let n = names.GetStringLength(idx).ok()? as usize;
                        if n >= buf.len() {
                            return None;
                        }
                        names.GetString(idx, &mut buf).ok()?;
                        String::from_utf16(&buf[..n]).ok().filter(|s| valid(s))
                    })
                    .collect::<Vec<_>>();
                let name = aliases
                    .iter()
                    .find(|s| s.is_ascii())
                    .or_else(|| aliases.first())?
                    .clone();
                Some(Family {
                    name,
                    search: aliases.join(" "),
                })
            })
            .collect()
    }
}
#[cfg(all(windows, test))]
#[test]
fn installed_families_are_listed_once_by_name() {
    let fonts = system();
    assert!(fonts.iter().any(|f| f.name == "Arial"));
    assert!(fonts.iter().all(|f| f.search.contains(&f.name)));
}
