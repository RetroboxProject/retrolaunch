//! Player assignment: which connected gamepad is player 1, 2, … .
//!
//! The order is persisted by a stable key per pad (`<guid>#<n>`, where `n`
//! counts pads sharing the same GUID in connection order) so two identical
//! controllers keep their relative order across restarts.

/// A connected pad: SDL instance id plus GUID, in connection order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub instance: u32,
    pub guid: String,
}

/// Stable keys of the pads, in the given (connection) order.
pub fn keys(pads: &[Connected]) -> Vec<String> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    pads.iter()
        .map(|p| {
            let guid = p.guid.to_ascii_lowercase();
            let n = seen.entry(guid.clone()).or_insert(0);
            let k = format!("{guid}#{n}");
            *n += 1;
            k
        })
        .collect()
}

/// Instance ids in player order: saved order first, new pads after, in
/// connection order.
pub fn order(pads: &[Connected], saved: &[String]) -> Vec<u32> {
    let ks = keys(pads);
    let mut out: Vec<u32> = Vec::with_capacity(pads.len());
    for s in saved {
        if let Some(i) = ks.iter().position(|k| k == s) {
            if !out.contains(&pads[i].instance) {
                out.push(pads[i].instance);
            }
        }
    }
    for p in pads {
        if !out.contains(&p.instance) {
            out.push(p.instance);
        }
    }
    out
}

/// New saved order after the user arranged `current` (instance ids in player
/// order): present pads first, then saved keys of pads that are not connected.
pub fn saved_after(pads: &[Connected], current: &[u32], old_saved: &[String]) -> Vec<String> {
    let ks = keys(pads);
    let mut out: Vec<String> = current
        .iter()
        .filter_map(|i| pads.iter().position(|p| p.instance == *i).map(|n| ks[n].clone()))
        .collect();
    for s in old_saved {
        if !out.contains(s) {
            out.push(s.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(i: u32, g: &str) -> Connected {
        Connected { instance: i, guid: g.into() }
    }

    #[test]
    fn identical_guids_get_numbered_keys() {
        let k = keys(&[pad(5, "AA"), pad(6, "BB"), pad(7, "aa")]);
        assert_eq!(k, ["aa#0", "bb#0", "aa#1"]);
    }

    #[test]
    fn saved_order_wins_and_new_pads_append() {
        let pads = [pad(1, "aa"), pad(2, "bb"), pad(3, "cc")];
        let saved = vec!["cc#0".to_string(), "aa#0".to_string(), "zz#0".to_string()];
        assert_eq!(order(&pads, &saved), [3, 1, 2]);
        assert_eq!(order(&pads, &[]), [1, 2, 3]);
    }

    #[test]
    fn instances_change_between_runs_but_keys_do_not() {
        let saved = vec!["aa#1".to_string(), "aa#0".to_string()];
        let first = [pad(10, "aa"), pad(11, "aa")];
        assert_eq!(order(&first, &saved), [11, 10]);
        let second = [pad(0, "aa"), pad(1, "aa")];
        assert_eq!(order(&second, &saved), [1, 0]);
    }

    #[test]
    fn saved_after_keeps_absent_pads() {
        let pads = [pad(1, "aa"), pad(2, "bb")];
        let s = saved_after(&pads, &[2, 1], &["zz#0".to_string(), "aa#0".to_string()]);
        assert_eq!(s, ["bb#0", "aa#0", "zz#0"]);
    }
}
