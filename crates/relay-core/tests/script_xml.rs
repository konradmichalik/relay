//! XML bodies arrive as a DOM `Document`, with the members `ijhttp` 2025.2 offers.

#[path = "script_support/mod.rs"]
mod support;

use relay_core::script::ScriptErrorKind;
use support::{eval_logged, response, run_with};

const XML: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE root>\
<root xmlns:a=\"urn:a\"><!--c--><item id=\"1\" note='x &amp; y'>hello &amp; &#65;&#x42;</item>\
<a:item><![CDATA[<x>]]></a:item><empty/></root>";

fn logged(expr: &str) -> String {
    eval_logged(expr, &response(200, "application/xml", XML))
}

#[test]
fn xml_content_types_give_a_document() {
    for content_type in [
        "application/xml",
        "text/xml; charset=UTF-8",
        "application/atom+xml",
    ] {
        let body = eval_logged(
            "response.body.nodeName + \" \" + response.body.nodeType",
            &response(200, content_type, "<feed/>"),
        );
        assert_eq!(body, "#document 9", "{content_type}");
    }
}

#[test]
fn elements_by_tag_name_and_text_content() {
    assert_eq!(
        logged("response.body.getElementsByTagName(\"item\").length"),
        "1"
    );
    assert_eq!(
        logged("response.body.getElementsByTagName(\"item\")[0].textContent"),
        "hello & AB"
    );
    assert_eq!(
        logged("response.body.getElementsByTagName(\"item\").item(0).getAttribute(\"note\")"),
        "x & y"
    );
    assert_eq!(
        logged("response.body.getElementsByTagName(\"a:item\")[0].textContent"),
        "<x>"
    );
    assert_eq!(
        logged("response.body.getElementsByTagName(\"*\").length"),
        "4"
    );
    assert_eq!(
        logged("response.body.getElementsByTagName(\"nope\").item(0)"),
        "null"
    );
    assert_eq!(
        logged("response.body.documentElement.textContent"),
        "hello & AB<x>"
    );
}

#[test]
fn node_tree_navigation() {
    assert_eq!(logged("response.body.documentElement.tagName"), "root");
    assert_eq!(logged("response.body.childNodes.length"), "1");
    assert_eq!(
        logged("response.body.documentElement.childNodes.length"),
        "4"
    );
    let first = "response.body.documentElement.firstChild";
    assert_eq!(
        logged(&format!(
            "[{first}.nodeType, {first}.nodeName, {first}.nodeValue].join(\"/\")"
        )),
        "8/#comment/c"
    );
    assert_eq!(logged(&format!("{first}.nextSibling.nodeName")), "item");
    assert_eq!(
        logged("response.body.documentElement.lastChild.previousSibling.firstChild.nodeName"),
        "#cdata-section"
    );
    assert_eq!(
        logged("response.body.getElementsByTagName(\"item\")[0].firstChild.nodeType"),
        "3"
    );
    assert_eq!(
        logged("response.body.getElementsByTagName(\"empty\")[0].parentNode.nodeName"),
        "root"
    );
    assert_eq!(
        logged("response.body.getElementById(\"1\").nodeName"),
        "item"
    );
    assert_eq!(logged("response.body.getElementById(\"2\")"), "null");
}

#[test]
fn values_as_in_ijhttp() {
    assert_eq!(logged("response.body.textContent"), "null");
    assert_eq!(logged("response.body.documentElement.nodeValue"), "null");
    assert_eq!(
        logged("response.body.documentElement.getAttribute(\"nope\")"),
        "null"
    );
    assert_eq!(logged("typeof response.body"), "object");
    assert_eq!(logged("JSON.stringify(response.body)"), "{}");
}

#[test]
fn malformed_xml_stays_text() {
    let body = "<root><item></root>";
    assert_eq!(
        eval_logged(
            "typeof response.body",
            &response(200, "application/xml", body)
        ),
        "string"
    );
    for broken in [
        "<a></b>",
        "<a/><b/>",
        "text",
        "<a x=1/>",
        "<a>&nope;</a>",
        "<a><!-- x</a>",
    ] {
        assert_eq!(
            eval_logged("typeof response.body", &response(200, "text/xml", broken)),
            "string",
            "{broken}"
        );
    }
}

#[test]
fn query_selector_is_reported_as_unsupported() {
    let outcome = run_with(
        "response.body.querySelector(\"item\");",
        &response(200, "application/xml", XML),
        &relay_core::script::Globals::new(),
    );
    let error = outcome.error.expect("unsupported");
    assert_eq!(error.kind, ScriptErrorKind::UnsupportedApi);
    assert!(error.message.contains("querySelector"), "{}", error.message);
}
