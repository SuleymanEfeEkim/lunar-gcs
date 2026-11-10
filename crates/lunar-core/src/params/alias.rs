//! Parameter name resolution across ArduPilot versions (SPEC 2.6, 009b).

use std::collections::HashMap;

/// Resolves the first existing parameter name and value from a list of candidate names.
pub fn resolve<'a>(params: &'a HashMap<String, f64>, names: &[&str]) -> Option<(&'a str, f64)> {
    for &name in names {
        if let Some((k, &val)) = params.get_key_value(name) {
            return Some((k.as_str(), val));
        }
        let upper = name.to_ascii_uppercase();
        if upper != name
            && let Some((k, &val)) = params.get_key_value(&upper)
        {
            return Some((k.as_str(), val));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_first_match() {
        let mut params = HashMap::new();
        params.insert("RTL_ALT_M".into(), 15.0);
        params.insert("RTL_ALT".into(), 1500.0);

        let res = resolve(&params, &["RTL_ALT_M", "RTL_ALT"]);
        assert_eq!(res, Some(("RTL_ALT_M", 15.0)));
    }

    #[test]
    fn test_resolve_fallback() {
        let mut params = HashMap::new();
        params.insert("RTL_ALT".into(), 1500.0);

        let res = resolve(&params, &["RTL_ALT_M", "RTL_ALT"]);
        assert_eq!(res, Some(("RTL_ALT", 1500.0)));
    }

    #[test]
    fn test_resolve_none() {
        let params = HashMap::new();
        let res = resolve(&params, &["RTL_ALT_M", "RTL_ALT"]);
        assert_eq!(res, None);
    }

    #[test]
    fn test_resolve_case_insensitive() {
        let mut params = HashMap::new();
        params.insert("RTL_ALT".into(), 1500.0);

        let res = resolve(&params, &["rtl_alt"]);
        assert_eq!(res, Some(("RTL_ALT", 1500.0)));
    }
}
