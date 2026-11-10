#[path = "resolve_support/mod.rs"]
mod support;

use relay_core::resolve::AllowEnv;
use support::{Workspace, body_text, error_codes, ok};

const POST: &str = "POST http://h/\nContent-Type: text/plain\n\n";

#[test]
fn file_bodies_are_read_relative_to_the_http_file_with_variables_substituted() {
    let ws = Workspace::new();
    ws.write(
        "api/data/payload.json",
        b"{\"v\": \"{{v}}\", \"m\": \"{{nope}}\"}",
    );
    let parsed = ws.parse_at(
        "api/r.http",
        &format!("@v = VAL\n\n{POST}< ./data/payload.json\n"),
    );

    assert_eq!(
        body_text(&ok(&parsed, &ws.ctx())),
        "{\"v\": \"VAL\", \"m\": \"{{nope}}\"}"
    );
}

#[test]
fn binary_file_bodies_are_sent_unchanged() {
    let ws = Workspace::new();
    let bytes = b"bin\x00\xff{{v}}".to_vec();
    ws.write("payload.bin", &bytes);
    let parsed = ws.parse(&format!("@v = VAL\n\n{POST}< payload.bin\n"));

    assert_eq!(ok(&parsed, &ws.ctx()).request.body, Some(bytes));
}

#[test]
fn inline_and_file_parts_are_joined_without_separators() {
    let ws = Workspace::new();
    ws.write("p.txt", b"raw {{v}} text");
    let parsed = ws.parse(&format!(
        "@v = VAL\n\n{POST}before {{{{v}}}}\n< ./p.txt\nafter\n\n\n"
    ));

    assert_eq!(
        body_text(&ok(&parsed, &ws.ctx())),
        "before VALraw VAL textafter"
    );
}

#[test]
fn the_file_path_may_contain_variables() {
    let ws = Workspace::new();
    ws.write("dev/p.txt", b"dev body");
    let parsed = ws.parse(&format!("@stage = dev\n\n{POST}< ./{{{{stage}}}}/p.txt\n"));

    assert_eq!(body_text(&ok(&parsed, &ws.ctx())), "dev body");
}

#[test]
fn a_missing_file_is_reported() {
    let ws = Workspace::new();
    let parsed = ws.parse(&format!("{POST}< ./nothere.txt\n"));

    assert_eq!(
        error_codes(&parsed, &ws.ctx()),
        vec!["resolve.missing_file"]
    );
}

#[test]
fn files_outside_the_workspace_need_trust() {
    let outer = Workspace::new();
    outer.write("secret.txt", b"secret");
    let root = outer.root().join("ws");
    std::fs::create_dir_all(&root).expect("mkdir");
    let path = root.join("r.http");
    let text = format!("{POST}< ../secret.txt\n");
    std::fs::write(&path, &text).expect("write");
    let parsed = relay_core::parse_file(&path, &text);
    let mut ctx = relay_core::resolve::ResolveContext::new(root);

    assert_eq!(
        error_codes(&parsed, &ctx),
        vec!["resolve.path_outside_workspace"]
    );

    ctx.trust.allow_outside_workspace = true;
    assert_eq!(body_text(&ok(&parsed, &ctx)), "secret");
}

#[test]
fn absolute_paths_inside_the_workspace_are_allowed() {
    let ws = Workspace::new();
    let file = ws.write("abs.txt", b"abs");
    let parsed = ws.parse(&format!("{POST}< {}\n", file.display()));

    assert_eq!(body_text(&ok(&parsed, &ws.ctx())), "abs");
}

#[cfg(unix)]
#[test]
fn symlinks_are_followed_before_the_workspace_check() {
    let outer = Workspace::new();
    let target = outer.write("outside/secret.txt", b"secret");
    let ws = Workspace::new();
    std::os::unix::fs::symlink(&target, ws.root().join("link.txt")).expect("symlink");
    let parsed = ws.parse(&format!("{POST}< ./link.txt\n"));

    assert_eq!(
        error_codes(&parsed, &ws.ctx()),
        vec!["resolve.path_outside_workspace"]
    );
}

#[test]
fn env_variables_in_file_bodies_need_trust() {
    let ws = Workspace::new();
    ws.write("p.txt", b"pkg={{$env.CARGO_PKG_NAME}}");
    let parsed = ws.parse(&format!("{POST}< p.txt\n"));
    let mut ctx = ws.ctx();

    assert_eq!(error_codes(&parsed, &ctx), vec!["resolve.env_not_allowed"]);

    ctx.trust.allow_env = AllowEnv::All;
    assert_eq!(body_text(&ok(&parsed, &ctx)), "pkg=relay-core");
}

#[test]
fn a_request_without_body_has_none() {
    let ws = Workspace::new();
    let parsed = ws.parse("GET http://h/\n");

    assert_eq!(ok(&parsed, &ws.ctx()).request.body, None);
}

#[test]
fn unsupported_dynamic_variables_in_file_bodies_stay_literal() {
    let ws = Workspace::new();
    ws.write("p.txt", b"a={{$notAThing}} b={{$uuid.x}}");
    let parsed = ws.parse(&format!("{POST}< p.txt\n"));

    assert_eq!(
        body_text(&ok(&parsed, &ws.ctx())),
        "a={{$notAThing}} b={{$uuid.x}}"
    );
}

#[test]
fn unsupported_dynamic_variables_in_inline_bodies_fail() {
    let ws = Workspace::new();
    let parsed = ws.parse(&format!("{POST}a={{{{$notAThing}}}}\n"));

    assert_eq!(
        error_codes(&parsed, &ws.ctx()),
        vec!["resolve.unsupported_variable"]
    );
}
