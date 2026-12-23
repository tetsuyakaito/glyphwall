// SPDX-License-Identifier: GPL-3.0-or-later
//! One namespace for the local message pipe, singleton mutex and settings directory.
use crate::win_policy::Error;
use std::{ffi::OsString, path::{Path, PathBuf}, sync::OnceLock};

pub(crate) struct Home {
    pub(crate) root: PathBuf,
    tag: u64,
}

fn select(
    raw: Option<&Path>,
    qa: bool,
    absolute: impl FnOnce(&Path) -> bool,
    hash: impl FnOnce(&Path) -> Result<u64, Error>,
) -> Result<Option<Home>, Error> {
    let Some(root) = raw.filter(|p| !p.as_os_str().is_empty()) else { return Ok(None) };
    if !qa {
        return Err(Error::protocol("GF_TEST_HOME requires a private windows-test-home build"));
    }
    if !absolute(root) {
        return Err(Error::protocol("GF_TEST_HOME must be absolute"));
    }
    // Do not normalize, canonicalize, lowercase, or convert to Unicode:
    // upstream hashes the exact Windows environment value as a wstring.
    Ok(Some(Home { root: root.into(), tag: hash(root)? }))
}

pub(crate) fn session_name(sid: &[u16], session: u32, home: Option<&Home>) -> Vec<u16> {
    let mut name: Vec<u16> = "Glyphfall-".encode_utf16().collect();
    name.extend_from_slice(sid);
    name.extend(format!("-{session}").encode_utf16());
    if let Some(home) = home {
        name.extend(format!("-test-{}", home.tag).encode_utf16());
    }
    name
}

#[cfg(all(windows,feature="windows-test-home"))]
fn native_hash(path: &Path) -> Result<u64, Error> {
    use std::os::windows::ffi::OsStrExt;
    extern "C" { fn gf_test_home_tag(units: *const u16, len: usize) -> u64; }
    let raw: Vec<u16> = path.as_os_str().encode_wide().collect();
    // Borrowed only during the call. No allocation/owned buffer crosses the ABI.
    Ok(unsafe { gf_test_home_tag(raw.as_ptr(), raw.len()) })
}
#[cfg(all(windows,not(feature="windows-test-home")))]
fn native_hash(_: &Path) -> Result<u64, Error> {
    Err(Error::protocol("GF_TEST_HOME requires a private windows-test-home build"))
}

type Selection = (Option<OsString>, Result<Option<Home>, Error>);
#[derive(Default)]
struct ScopeCache(OnceLock<Selection>);
impl ScopeCache {
    fn resolve(
        &self,
        raw: Option<OsString>,
        qa: bool,
        absolute: impl FnOnce(&Path) -> bool,
        hash: impl FnOnce(&Path) -> Result<u64, Error>,
    ) -> Result<Option<&Home>, Error> {
        let raw = raw.filter(|v| !v.is_empty());
        let (first, selected) = self.0.get_or_init(|| {
            let result = select(raw.as_deref().map(Path::new), qa, absolute, hash);
            (raw.clone(), result)
        });
        // Reject scope changes rather than pair an old server name with new
        // settings or route a test request to a production pipe.
        if first != &raw {
            return Err(Error::protocol("GF_TEST_HOME changed after Windows scope initialization"));
        }
        selected.as_ref().map(Option::as_ref).map_err(Clone::clone)
    }
}

#[cfg(windows)]
pub(crate) fn current() -> Result<Option<&'static Home>, Error> {
    static CACHE: ScopeCache = ScopeCache(OnceLock::new());
    CACHE.resolve(std::env::var_os("GF_TEST_HOME"), cfg!(feature="windows-test-home"),
                  Path::is_absolute, native_hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sid() -> Vec<u16> { "S-1-5-5-17-29".encode_utf16().collect() }
    #[test]
    fn both_modes_preserve_production_names_for_absent_and_empty() {
        for raw in [None, Some(Path::new(""))] {
            for qa in [false, true] {
                let h = select(raw, qa, |_| panic!("no path"), |_| panic!("no hash")).unwrap();
                assert!(h.is_none());
                assert_eq!(String::from_utf16(&session_name(&sid(), 7, h.as_ref())).unwrap(),
                           "Glyphfall-S-1-5-5-17-29-7");
            }
        }
    }
    #[test]
    fn retail_and_invalid_roots_do_not_select_any_namespace() {
        let p = Some(Path::new("example"));
        assert_eq!(select(p, false, |_| panic!("unused"), |_| panic!("unused")).err().unwrap().action,
                   "GF_TEST_HOME requires a private windows-test-home build");
        assert_eq!(select(p, true, |_| false, |_| panic!("unused")).err().unwrap().action,
                   "GF_TEST_HOME must be absolute");
        assert_eq!(select(p, true, |_| true, |_| Err(Error::protocol("hash failed")))
                   .err().unwrap().action, "hash failed");
    }
    #[test]
    fn scope_mutation_cannot_switch_between_test_and_production() {
        let c = ScopeCache::default();
        let home = Some(OsString::from(r"C:\Glyphfall 夜"));
        assert!(c.resolve(home.clone(), true, |_| true, |_| Ok(42)).unwrap().is_some());
        assert_eq!(c.resolve(None, true, |_| panic!(), |_| panic!()).err().unwrap().action,
                   "GF_TEST_HOME changed after Windows scope initialization");
        assert!(c.resolve(Some("C:/Glyphfall 夜".into()), true, |_| panic!(), |_| panic!()).is_err());
        assert_eq!(c.resolve(home.clone(), true, |_| panic!(), |_| panic!()).unwrap().unwrap().tag, 42);
        let c = ScopeCache::default();
        assert!(c.resolve(None, true, |_| panic!(), |_| panic!()).unwrap().is_none());
        assert!(c.resolve(Some(OsString::new()), true, |_| panic!(), |_| panic!()).unwrap().is_none());
        assert!(c.resolve(home, true, |_| panic!(), |_| panic!()).is_err());
    }
    // Pure even on native Windows: exercise OS path parsing + target C++ hash
    // without calling Scope::current(), opening a named pipe or touching files.
    #[cfg(all(windows,feature="windows-test-home"))]
    #[test]
    fn native_qa_root_validation_and_raw_units() {
        use std::os::windows::ffi::OsStringExt;
        for raw in [r"relative", r"C:drive-relative", r"\rooted-without-drive"] {
            assert!(select(Some(Path::new(raw)), true, Path::is_absolute, native_hash).is_err());
        }
        for root in [OsString::from(r"C:\Test 夜"), OsString::from(r"\\host\share\private"),
                     OsString::from_wide(&[67, 58, 92, 0xd800])] {
            let path = Path::new(&root);
            let home = select(Some(path), true, Path::is_absolute, native_hash).unwrap().unwrap();
            assert_eq!(home.root.as_os_str(), path.as_os_str());
            assert_eq!(home.tag, native_hash(path).unwrap());
            assert!(String::from_utf16(&session_name(&sid(), 3, Some(&home))).unwrap()
                    .starts_with("Glyphfall-S-1-5-5-17-29-3-test-"));
        }
    }
    #[test]
    fn qa_shares_exact_home_and_unsigned_decimal_session_suffix() {
        for (r, tag) in [(r"C:\Glyphfall 夜", 0), (r"C:/Glyphfall 夜", u64::MAX)] {
            let p = Path::new(r);
            // Script the Windows absolute-path check in host-only tests.
            let h = select(Some(p), true, |q| q == p, |q| {
                assert_eq!(q.as_os_str(), p.as_os_str()); Ok(tag)
            }).unwrap().unwrap();
            assert_eq!(h.root.as_os_str(), p.as_os_str());
            assert_eq!(String::from_utf16(&session_name(&sid(), 7, Some(&h))).unwrap(),
                       format!("Glyphfall-S-1-5-5-17-29-7-test-{tag}"));
        }
    }
}
