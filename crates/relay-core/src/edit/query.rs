use std::ops::Range;

use super::form::QueryParam;

/// Where the query of a URL text lies. Offsets are bytes in the URL text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UrlQuery {
    /// Offset of `?`, if the URL has a query.
    pub mark: Option<usize>,
    /// Raw `name=value` pieces between `&`.
    pub params: Vec<Range<usize>>,
    /// Offset of `#`, or the URL length without a fragment.
    pub fragment: usize,
}

/// Splits at the first `?` and the first `#` after it; a `#` before any `?` starts the fragment.
pub(super) fn split(url: &str) -> UrlQuery {
    let hash = url.find('#').unwrap_or(url.len());
    let mark = url[..hash].find('?');
    let fragment = mark.map_or(hash, |at| url[at..].find('#').map_or(url.len(), |h| at + h));
    let params = mark.map_or_else(Vec::new, |at| {
        let query = at + 1..fragment;
        if query.is_empty() {
            return Vec::new();
        }
        let mut ranges = Vec::new();
        let mut start = query.start;
        for (i, _) in url[query.clone()].match_indices('&') {
            ranges.push(start..query.start + i);
            start = query.start + i + 1;
        }
        ranges.push(start..query.end);
        ranges
    });
    UrlQuery {
        mark,
        params,
        fragment,
    }
}

pub(super) fn param(raw: &str) -> QueryParam {
    match raw.split_once('=') {
        Some((name, value)) => QueryParam {
            name: name.to_owned(),
            value: Some(value.to_owned()),
        },
        None => QueryParam {
            name: raw.to_owned(),
            value: None,
        },
    }
}

pub(super) fn raw(param: &QueryParam) -> String {
    match &param.value {
        Some(value) => format!("{}={value}", param.name),
        None => param.name.clone(),
    }
}

pub(super) fn params(url: &str) -> Vec<QueryParam> {
    split(url)
        .params
        .into_iter()
        .map(|range| param(&url[range]))
        .collect()
}

/// The URL `url` becomes with `params` as its query; no parameters drop the `?`.
pub(super) fn with_params(url: &str, params: &[QueryParam]) -> String {
    let split = split(url);
    let base = &url[..split.mark.unwrap_or(split.fragment)];
    let fragment = &url[split.fragment..];
    if params.is_empty() {
        return format!("{base}{fragment}");
    }
    let query: Vec<String> = params.iter().map(raw).collect();
    format!("{base}?{}{fragment}", query.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_query_and_fragment() {
        let url = "{{host}}/a?x=1&&flag&y=a=b#top?no";
        let split = split(url);
        assert_eq!(split.mark, Some(10));
        let raws: Vec<&str> = split.params.iter().map(|r| &url[r.clone()]).collect();
        assert_eq!(raws, ["x=1", "", "flag", "y=a=b"]);
        assert_eq!(&url[split.fragment..], "#top?no");
        assert_eq!(params(url).iter().map(raw).collect::<Vec<_>>(), raws);
        assert_eq!(with_params(url, &params(url)), url);
    }

    #[test]
    fn without_query_or_with_an_empty_one() {
        assert_eq!(split("/a#b?c").mark, None);
        assert_eq!(split("/a#b?c").fragment, 2);
        assert!(split("/a?").params.is_empty());
        assert_eq!(with_params("/a?#f", &[]), "/a#f");
    }
}
