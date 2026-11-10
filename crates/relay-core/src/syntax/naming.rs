use std::collections::HashMap;

use super::model::Request;

/// Assigns 1-based positions and unique keys. An explicit `@name` wins over
/// the `###` title. As observed in `ijhttp` 2025.2, duplicate names get a
/// suffix that counts among the duplicates only (`title#1`, `title#2`),
/// while unnamed requests use their file position (`#3`).
pub(super) fn assign_keys(requests: &mut [Request]) {
    let mut totals: HashMap<String, usize> = HashMap::new();
    for request in requests.iter() {
        if let Some(name) = display_name(request) {
            *totals.entry(name.to_owned()).or_default() += 1;
        }
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (idx, request) in requests.iter_mut().enumerate() {
        let key = match display_name(request) {
            Some(name) if totals.get(name).copied().unwrap_or(0) > 1 => {
                let nth = seen.entry(name.to_owned()).or_default();
                *nth += 1;
                format!("{name}#{nth}")
            }
            Some(name) => name.to_owned(),
            None => format!("#{}", idx + 1),
        };
        request.position = idx + 1;
        request.key = key;
    }
}

fn display_name(request: &Request) -> Option<&str> {
    request
        .name
        .as_ref()
        .or(request.title.as_ref())
        .map(|n| n.value.as_str())
}
