//! The source splices of one edit. Each touches only the bytes of the part it edits: a changed
//! header value replaces the value, a moved header swaps line contents, a new line goes after its
//! siblings with the block's line ending.

use std::ops::Range;

use crate::span::Span;
use crate::syntax::{ParsedFile, Request, SegmentKind};

use super::form::{FormHeader, QueryParam, RequestForm, normalize_body};
use super::lines::{Splice, eol_of, is_blank_line, line_end, line_start, whole_line, with_eol};
use super::query::{self, raw};
use super::url::{UrlMap, diff};
use super::{EditError, RequestEdit};

pub(super) struct Target<'a> {
    source: &'a str,
    parsed: &'a ParsedFile,
    request: &'a Request,
    eol: &'static str,
}

impl<'a> Target<'a> {
    pub fn new(parsed: &'a ParsedFile, request: &'a Request) -> Self {
        Self {
            source: &parsed.source,
            parsed,
            request,
            eol: eol_of(&parsed.source, request),
        }
    }

    pub fn splices(
        &self,
        form: &RequestForm,
        edit: &RequestEdit,
    ) -> Result<Vec<Splice>, EditError> {
        Ok(match edit {
            RequestEdit::SetName { name } => self.name(name.trim()),
            RequestEdit::SetMethod { method } => self.method(method.trim()),
            RequestEdit::SetUrl { url } => {
                let (old, new) = diff(&self.request.url.text, url.trim());
                vec![self.url_splice(old, &url.trim()[new])?]
            }
            RequestEdit::SetQueryParam { index, name, value } => {
                let raws = self.raws();
                let param = QueryParam {
                    name: name.trim().to_owned(),
                    value: value.as_deref().map(|v| v.trim().to_owned()),
                };
                vec![self.url_splice(raws[*index].clone(), &raw(&param))?]
            }
            RequestEdit::AddQueryParam { name, value } => {
                let param = QueryParam {
                    name: name.trim().to_owned(),
                    value: value.as_deref().map(|v| v.trim().to_owned()),
                };
                vec![self.add_param(&raw(&param))?]
            }
            RequestEdit::RemoveQueryParam { index } => vec![self.remove_param(*index)?],
            RequestEdit::MoveQueryParam { from, to } => {
                self.move_params(&form.query, *from, *to)?
            }
            RequestEdit::SetHeader { index, name, value } => {
                self.set_header(*index, name.trim(), value.trim())
            }
            RequestEdit::AddHeader { name, value } => {
                vec![self.add_header(name.trim(), value.trim())]
            }
            RequestEdit::RemoveHeader { index } => {
                let span = self.request.headers[*index].span;
                vec![Splice::new(whole_line(self.source, span.start.offset), "")]
            }
            RequestEdit::MoveHeader { from, to } => self.move_headers(&form.headers, *from, *to),
            RequestEdit::SetBody { text } => self.body(&normalize_body(text)).into_iter().collect(),
        })
    }

    fn name(&self, name: &str) -> Vec<Splice> {
        let request = self.request;
        let tag = request.name.as_ref();
        let title = request.title.as_ref();
        if name.is_empty() {
            let mut splices: Vec<Splice> = tag
                .map(|tag| Splice::new(whole_line(self.source, tag.span.start.offset), ""))
                .into_iter()
                .collect();
            if let Some(title) = title {
                let separator = request.span.start.offset + "###".len();
                splices.push(Splice::new(separator..title.span.end.offset, ""));
            }
            return splices;
        }
        if let Some(existing) = tag.or(title) {
            return vec![Splice::new(existing.span.range(), name)];
        }
        let before = request
            .pre_request_handlers
            .first()
            .map_or(request.url.span.start.offset, |h| h.span.start.offset);
        let at = line_start(self.source, before);
        vec![Splice::insert(at, format!("# @name {name}{}", self.eol))]
    }

    fn method(&self, method: &str) -> Vec<Splice> {
        let request = self.request;
        if request.method_implicit {
            if method == "GET" {
                return Vec::new();
            }
            return vec![Splice::insert(
                request.url.span.start.offset,
                format!("{method} "),
            )];
        }
        vec![Splice::new(request.method.span.range(), method)]
    }

    fn url_map(&self) -> Result<UrlMap, EditError> {
        UrlMap::new(self.source, self.request).ok_or_else(super::unsupported)
    }

    fn url_splice(&self, range: Range<usize>, text: &str) -> Result<Splice, EditError> {
        Ok(self.url_map()?.splice(self.source, range, text))
    }

    fn raws(&self) -> Vec<Range<usize>> {
        query::split(&self.request.url.text).params
    }

    fn add_param(&self, raw: &str) -> Result<Splice, EditError> {
        let split = query::split(&self.request.url.text);
        let text = match split.mark {
            None => format!("?{raw}"),
            Some(_) if split.params.is_empty() => raw.to_owned(),
            Some(_) => format!("&{raw}"),
        };
        self.url_splice(split.fragment..split.fragment, &text)
    }

    fn remove_param(&self, index: usize) -> Result<Splice, EditError> {
        let split = query::split(&self.request.url.text);
        let params = &split.params;
        let range = match (index, params.len()) {
            (_, 1) => split.mark.unwrap_or(params[0].start)..params[0].end,
            (0, _) => params[0].start..params[1].start,
            _ => params[index - 1].end..params[index].end,
        };
        self.url_splice(range, "")
    }

    fn move_params(
        &self,
        params: &[QueryParam],
        from: usize,
        to: usize,
    ) -> Result<Vec<Splice>, EditError> {
        let raws = self.raws();
        let map = self.url_map()?;
        Ok(rotated(params, from, to)
            .into_iter()
            .map(|(slot, param)| map.splice(self.source, raws[slot].clone(), &raw(param)))
            .collect())
    }

    fn set_header(&self, index: usize, name: &str, value: &str) -> Vec<Splice> {
        let header = &self.request.headers[index];
        if header.value.value.is_empty() || value.is_empty() {
            return vec![Splice::new(header.span.range(), header_line(name, value))];
        }
        let mut splices = Vec::new();
        if header.name.value != name {
            splices.push(Splice::new(header.name.span.range(), name));
        }
        if header.value.value != value {
            splices.push(Splice::new(header.value.span.range(), value));
        }
        splices
    }

    fn add_header(&self, name: &str, value: &str) -> Splice {
        let line = header_line(name, value);
        let anchor = line_end(self.source, self.last_head_line());
        if self.source[..anchor].ends_with('\n') {
            Splice::insert(anchor, format!("{line}{}", self.eol))
        } else {
            Splice::insert(anchor, format!("{}{line}", self.eol))
        }
    }

    /// An offset on the last line of the request line, its continuations and the headers.
    fn last_head_line(&self) -> usize {
        let request = self.request;
        let url_end = request.url.span.end.offset;
        let version_end = request
            .http_version
            .as_ref()
            .map_or(url_end, |v| v.span.end.offset);
        request
            .headers
            .last()
            .map_or(url_end.max(version_end), |h| h.span.end.offset)
    }

    fn move_headers(&self, headers: &[FormHeader], from: usize, to: usize) -> Vec<Splice> {
        let spans: Vec<Span> = self.request.headers.iter().map(|h| h.span).collect();
        let texts: Vec<&str> = spans.iter().map(|s| &self.source[s.range()]).collect();
        let order: Vec<usize> = (0..headers.len()).collect();
        rotated(&order, from, to)
            .into_iter()
            .map(|(slot, &source)| Splice::new(spans[slot].range(), texts[source]))
            .collect()
    }

    /// End of the request line, continuation lines, headers and comments between them.
    fn head_end(&self) -> usize {
        let span = self.request.span.range();
        let segments = self
            .parsed
            .segments
            .iter()
            .filter(|s| span.contains(&s.span.start.offset));
        let mut end = None;
        for segment in segments {
            match (segment.kind, end) {
                (SegmentKind::RequestLine, _)
                | (
                    SegmentKind::UrlContinuation
                    | SegmentKind::Header
                    | SegmentKind::Comment
                    | SegmentKind::Invalid,
                    Some(_),
                ) => end = Some(segment.span.end.offset),
                (_, Some(_)) => break,
                _ => {}
            }
        }
        end.unwrap_or(span.end)
    }

    fn body(&self, text: &str) -> Option<Splice> {
        let source = self.source;
        let head = self.head_end();
        let body = self.request.body.as_ref().map(|b| b.span.range());
        match body {
            Some(range) if text.is_empty() => {
                Some(Splice::new(head..line_end(source, range.end), ""))
            }
            Some(range) => Some(Splice::new(range, with_eol(text, self.eol))),
            None if text.is_empty() => None,
            None => Some(self.add_body(head, &with_eol(text, self.eol))),
        }
    }

    fn add_body(&self, head: usize, text: &str) -> Splice {
        let (source, eol) = (self.source, self.eol);
        let in_request = head < self.request.span.end.offset;
        let (at, prefix) = if in_request && is_blank_line(source, head) {
            let end = line_end(source, head);
            let prefix = if source[..end].ends_with('\n') {
                ""
            } else {
                eol
            };
            (end, prefix.to_owned())
        } else if source[..head].ends_with('\n') {
            (head, eol.to_owned())
        } else {
            (head, format!("{eol}{eol}"))
        };
        let separated = at < source.len() && !is_blank_line(source, at);
        let suffix = if separated {
            format!("{eol}{eol}")
        } else {
            eol.to_owned()
        };
        Splice::insert(at, format!("{prefix}{text}{suffix}"))
    }
}

fn header_line(name: &str, value: &str) -> String {
    if value.is_empty() {
        format!("{name}:")
    } else {
        format!("{name}: {value}")
    }
}

/// The slots whose item changes when `from` moves to `to`, with the item that lands there.
fn rotated<T>(items: &[T], from: usize, to: usize) -> Vec<(usize, &T)> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    let moved = order.remove(from);
    order.insert(to, moved);
    order
        .into_iter()
        .enumerate()
        .filter(|(slot, source)| slot != source)
        .map(|(slot, source)| (slot, &items[source]))
        .collect()
}
