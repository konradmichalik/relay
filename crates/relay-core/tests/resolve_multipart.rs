//! Multipart form bodies, compared with what `ijhttp` 2025.2 sends (its boundary is random, so
//! the expected bytes use the boundary from the file instead).

#[path = "resolve_support/mod.rs"]
mod support;

use support::{Workspace, body_text, error_codes, ok};

const FORM: &str = "POST http://h/\nContent-Type: multipart/form-data; boundary=WebAppBoundary\n\n";

#[test]
fn a_text_field_and_a_file_field_are_encoded_as_ijhttp_does() {
    let ws = Workspace::new();
    ws.write("data.txt", b"hello file\nline2\n");
    let parsed = ws.parse(&format!(
        "@u = alice\n\n{FORM}--WebAppBoundary\n\
         Content-Disposition: form-data; name=\"field\"\n\
         Content-Type: text/plain\n\n\
         value {{{{u}}}}\n\
         --WebAppBoundary\n\
         Content-Disposition: form-data; name=\"file\"; filename=\"data.txt\"\n\
         Content-Type: text/plain\n\n\
         < ./data.txt\n\
         --WebAppBoundary--\n"
    ));

    assert_eq!(
        body_text(&ok(&parsed, &ws.ctx())),
        "--WebAppBoundary\r\n\
         content-disposition: form-data; name=\"field\"\r\n\
         content-length: 11\r\n\
         content-type: text/plain; charset=UTF-8\r\n\r\n\
         value alice\r\n\
         --WebAppBoundary\r\n\
         content-disposition: form-data; name=\"file\"; filename=\"data.txt\"\r\n\
         content-length: 17\r\n\
         content-type: text/plain\r\n\
         content-transfer-encoding: binary\r\n\r\n\
         hello file\nline2\n\r\n\
         --WebAppBoundary--\r\n"
    );
}

#[test]
fn binary_file_parts_are_sent_unchanged() {
    let ws = Workspace::new();
    ws.write("bin.dat", b"\x00\x01\xff\xfe\r\nbin\n");
    let parsed = ws.parse(&format!(
        "{FORM}--WebAppBoundary\n\
         Content-Disposition: form-data; name=\"bin\"; filename=\"bin.dat\"\n\n\
         < ./bin.dat\n\
         --WebAppBoundary--\n"
    ));

    let mut expected = b"--WebAppBoundary\r\n\
        content-disposition: form-data; name=\"bin\"; filename=\"bin.dat\"\r\n\
        content-length: 10\r\n\
        content-type: */*\r\n\
        content-transfer-encoding: binary\r\n\r\n"
        .to_vec();
    expected.extend_from_slice(b"\x00\x01\xff\xfe\r\nbin\n\r\n--WebAppBoundary--\r\n");
    assert_eq!(ok(&parsed, &ws.ctx()).request.body, Some(expected));
}

#[test]
fn part_headers_and_content_are_normalised() {
    let ws = Workspace::new();
    ws.write("data.txt", b"hello\n");
    let parsed = ws.parse(&format!(
        "{FORM}preamble\n\
         --WebAppBoundary\n\
         Content-Disposition: form-data; name=a; extra=\"z\"\n\
         X-Custom: dropped\n\n\n \
         x \n\n\
         --WebAppBoundary\n\
         content-disposition: form-data; name=\"f\"; filename=\"d.txt\"\n\n\
         < ./data.txt\n\n\n\
         --WebAppBoundary\n\
         Content-Disposition: form-data; name=\"empty\"\n\n\
         --WebAppBoundary\n\
         Content-Type: application/json\n\n\
         {{\"a\": 1,\n \"b\": 2}}\n\
         --WebAppBoundary\n\
         Content-Disposition: form-data; name=\"c\"\n\
         Content-Type: text/plain; charset=ISO-8859-1\n\n\
         before\n< ./data.txt\nafter\n"
    ));

    assert_eq!(
        body_text(&ok(&parsed, &ws.ctx())),
        "--WebAppBoundary\r\n\
         content-disposition: form-data; name=\"a\"\r\n\
         content-length: 2\r\n\
         content-type: */*; charset=UTF-8\r\n\r\n \
         x\r\n\
         --WebAppBoundary\r\n\
         content-disposition: form-data; name=\"f\"; filename=\"d.txt\"\r\n\
         content-length: 6\r\n\
         content-type: */*\r\n\
         content-transfer-encoding: binary\r\n\r\n\
         hello\n\r\n\
         --WebAppBoundary\r\n\
         content-disposition: form-data; name=\"empty\"\r\n\
         content-length: 0\r\n\
         content-type: */*; charset=UTF-8\r\n\r\n\r\n\
         --WebAppBoundary\r\n\
         content-disposition: form-data; name=\"3\"\r\n\
         content-length: 17\r\n\
         content-type: application/json; charset=UTF-8\r\n\r\n\
         {\"a\": 1,\n \"b\": 2}\r\n\
         --WebAppBoundary\r\n\
         content-disposition: form-data; name=\"c\"\r\n\
         content-length: 17\r\n\
         content-type: text/plain; charset=ISO-8859-1\r\n\r\n\
         beforehello\nafter\r\n\
         --WebAppBoundary--\r\n"
    );
}

#[test]
fn other_multipart_types_are_sent_as_written() {
    let ws = Workspace::new();
    let parsed = ws.parse(
        "POST http://h/\nContent-Type: multipart/mixed; boundary=B\n\n\
         --B\nContent-Type: text/plain\n\none\n--B--\n",
    );

    assert_eq!(
        body_text(&ok(&parsed, &ws.ctx())),
        "--B\nContent-Type: text/plain\n\none\n--B--"
    );
}

#[test]
fn a_missing_part_file_is_reported() {
    let ws = Workspace::new();
    let parsed = ws.parse(&format!(
        "{FORM}--WebAppBoundary\n\
         Content-Disposition: form-data; name=\"f\"; filename=\"x\"\n\n\
         < ./nothere.txt\n\
         --WebAppBoundary--\n"
    ));

    assert_eq!(
        error_codes(&parsed, &ws.ctx()),
        vec!["resolve.missing_file"]
    );
}
