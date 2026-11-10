use relay_core::curl::{
    BasicAuth, CurlBody, CurlError, FormField, FormValue, parse_curl, split_words, to_http,
};

#[test]
fn words_follow_shell_quoting() {
    let words = split_words(
        r#"curl 'a b' "c \"d\" \$e" f\ g $'h\nI\'j' \
  --next"#,
    )
    .expect("splits");

    assert_eq!(
        words,
        ["curl", "a b", "c \"d\" $e", "f g", "h\nI'j", "--next"]
    );
}

#[test]
fn unterminated_quotes_are_errors() {
    assert_eq!(split_words("curl 'oops"), Err(CurlError::UnterminatedQuote));
    assert_eq!(
        split_words("curl \"oops"),
        Err(CurlError::UnterminatedQuote)
    );
}

#[test]
fn a_command_without_url_is_an_error() {
    assert_eq!(parse_curl("curl -X POST"), Err(CurlError::MissingUrl));
    assert_eq!(parse_curl("wget https://x"), Err(CurlError::NotCurl));
}

#[test]
fn plain_get_has_no_method_or_body() {
    let request = parse_curl("curl https://api.example.com/ping").expect("parses");

    assert_eq!(request.method, "GET");
    assert_eq!(request.url, "https://api.example.com/ping");
    assert!(request.headers.is_empty());
    assert_eq!(request.body, None);
    assert!(request.notes.is_empty());
}

#[test]
fn headers_data_and_basic_auth_are_taken_over() {
    let request = parse_curl(
        "curl -X PUT --url 'https://api.example.com/books/1' \\\n  -H 'Content-Type: application/json' \\\n  -H 'X-Trace:  abc ' \\\n  -u 'alice:s3cr:et' \\\n  --data-raw '{\"title\":\"Dune\"}'",
    )
    .expect("parses");

    assert_eq!(request.method, "PUT");
    assert_eq!(request.url, "https://api.example.com/books/1");
    assert_eq!(
        request.headers,
        [
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("X-Trace".to_owned(), "abc".to_owned()),
        ]
    );
    assert_eq!(
        request.basic_auth,
        Some(BasicAuth {
            user: "alice".to_owned(),
            password: Some("s3cr:et".to_owned()),
        })
    );
    assert_eq!(
        request.body,
        Some(CurlBody::Text("{\"title\":\"Dune\"}".to_owned()))
    );
}

#[test]
fn several_data_flags_are_joined_and_imply_post() {
    let request =
        parse_curl("curl https://x.test/form -d a=1 --data b=2 --data-binary c=3").expect("parses");

    assert_eq!(request.method, "POST");
    assert_eq!(request.body, Some(CurlBody::Text("a=1&b=2&c=3".to_owned())));
}

#[test]
fn get_flag_moves_data_into_the_query() {
    let request =
        parse_curl("curl -G 'https://x.test/search?q=1' -d page=2 -d size=10").expect("parses");

    assert_eq!(request.method, "GET");
    assert_eq!(request.url, "https://x.test/search?q=1&page=2&size=10");
    assert_eq!(request.body, None);
}

#[test]
fn data_from_a_file_becomes_a_file_body() {
    let request = parse_curl("curl https://x.test -d @payload.json").expect("parses");

    assert_eq!(
        request.body,
        Some(CurlBody::File("payload.json".to_owned()))
    );
    assert!(request.notes.iter().any(|n| n.contains("payload.json")));
}

#[test]
fn forms_become_multipart_fields() {
    let request = parse_curl(
        "curl https://x.test/upload -F 'title=Dune' -F 'cover=@img/cover.png;type=image/png'",
    )
    .expect("parses");

    assert_eq!(request.method, "POST");
    assert_eq!(
        request.body,
        Some(CurlBody::Form(vec![
            FormField {
                name: "title".to_owned(),
                value: FormValue::Text("Dune".to_owned()),
            },
            FormField {
                name: "cover".to_owned(),
                value: FormValue::File {
                    path: "img/cover.png".to_owned(),
                    content_type: Some("image/png".to_owned()),
                },
            },
        ]))
    );
}

#[test]
fn grouped_and_attached_short_flags_are_understood() {
    let request =
        parse_curl("curl -sSLk -XPATCH -HAccept:text/plain https://x.test").expect("parses");

    assert_eq!(request.method, "PATCH");
    assert_eq!(
        request.headers,
        [("Accept".to_owned(), "text/plain".to_owned())]
    );
}

#[test]
fn ignored_and_unknown_flags_leave_notes() {
    let request = parse_curl(
        "curl --compressed -i --frobnicate -o out.txt https://x.test --retry 3 --max-time 5",
    )
    .expect("parses");

    assert_eq!(request.url, "https://x.test");
    let notes = request.notes.join("\n");
    assert!(notes.contains("--compressed"), "{notes}");
    assert!(notes.contains("--frobnicate"), "{notes}");
    assert!(notes.contains("-o"), "{notes}");
    assert!(notes.contains("--max-time"), "{notes}");
}

#[test]
fn chrome_style_copy_as_curl_is_understood() {
    let request = parse_curl(
        "curl 'https://api.example.com/graphql' \\\n  -H 'accept: */*' \\\n  -H 'content-type: application/json' \\\n  -b 'session=abc' \\\n  -A 'Mozilla/5.0' \\\n  --data-raw $'{\"query\":\"{ me { id } }\"}' \\\n  --compressed",
    )
    .expect("parses");

    assert_eq!(request.method, "POST");
    assert_eq!(
        request.headers,
        [
            ("accept".to_owned(), "*/*".to_owned()),
            ("content-type".to_owned(), "application/json".to_owned()),
            ("Cookie".to_owned(), "session=abc".to_owned()),
            ("User-Agent".to_owned(), "Mozilla/5.0".to_owned()),
        ]
    );
}

#[test]
fn http_block_lists_method_headers_auth_and_body() {
    let request = parse_curl(
        "curl -X POST https://api.example.com/login -H 'Accept: application/json' -u alice:pw -d 'user=alice&remember=1'",
    )
    .expect("parses");

    assert_eq!(
        to_http(&request),
        "### Imported from curl\n\
         POST https://api.example.com/login\n\
         Accept: application/json\n\
         Content-Type: application/x-www-form-urlencoded\n\
         Authorization: Basic alice pw\n\
         \n\
         user=alice&remember=1\n"
    );
}

#[test]
fn http_block_for_a_form_is_multipart() {
    let request = parse_curl(
        "curl https://x.test/upload -H 'Content-Type: multipart/form-data' -F title=Dune -F 'cover=@cover.png;type=image/png'",
    )
    .expect("parses");

    assert_eq!(
        to_http(&request),
        "### Imported from curl\n\
         POST https://x.test/upload\n\
         Content-Type: multipart/form-data; boundary=WebAppBoundary\n\
         \n\
         --WebAppBoundary\n\
         Content-Disposition: form-data; name=\"title\"\n\
         \n\
         Dune\n\
         --WebAppBoundary\n\
         Content-Disposition: form-data; name=\"cover\"; filename=\"cover.png\"\n\
         Content-Type: image/png\n\
         \n\
         < ./cover.png\n\
         --WebAppBoundary--\n"
    );
}

#[test]
fn http_block_for_a_file_body_points_at_the_file() {
    let request = parse_curl(
        "curl https://x.test -H 'Content-Type: application/json' --data-binary @data/a.json",
    )
    .expect("parses");

    assert_eq!(
        to_http(&request),
        "### Imported from curl\n\
         POST https://x.test\n\
         Content-Type: application/json\n\
         \n\
         < ./data/a.json\n"
    );
}
