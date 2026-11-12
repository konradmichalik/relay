"""Helpers for conformance/run.sh: prepare a case, talk to the echo server, normalise and diff.

Standard library only, run with `python3 -I`. Subcommands: port, prepare, wait, collect, compare, summary,
and cli-prepare, cli-compare for `run.sh --cli`.
"""

import argparse
import hashlib
import json
import platform
import re
import shutil
import socket
import sys
import time
import tomllib
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

TOOLS = ("ijhttp", "relay")
CASE_KEYS = {
    "description", "tags", "files", "env", "env_file", "private_env_file",
    "variables", "private_variables", "globals", "expected_differences",
}
VOLATILE_HEADERS = {
    "user-agent", "host", "content-length", "accept-encoding", "connection", "date", "x-conformance-run",
}
INSTRUMENTATION_PREFIX = "conformance: "
GLOBALS_VARIABLE = "conformanceGlobals"
DOCKER_IMAGE = "jetbrains/intellij-http-client"
SYNTHETIC_RESPONSE = "Response"
SYNTHETIC_HANDLER = "Response Handler"
SYNTHETIC_VALIDATION = "Request Validation"
# ijhttp's testcase for a pre-request handler; relay reports its failure as a script.* error.
SYNTHETIC_PRE_REQUEST = "Pre-request Handler"
EXIT_CODE_KINDS = ("transport.", "parse.", "resolve.")

SEP = r"(?::|%3A|%3a)"
PLACEHOLDERS = (
    ("<uuid>", re.compile(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")),
    ("<timestamp>", re.compile(
        rf"\d{{4}}-\d{{2}}-\d{{2}}T\d{{2}}{SEP}\d{{2}}{SEP}\d{{2}}(?:\.\d+)?(?:Z|(?:[+-]|%2B|%2b)\d{{2}}{SEP}?\d{{2}})?"
    )),
    ("<timestamp>", re.compile(r"(?<!\d)1\d{9}(?:\d{3})?(?!\d)")),
)


def fail(message):
    print(f"harness: {message}", file=sys.stderr)
    sys.exit(2)


# Case loading and preparation

def load_case(case_dir):
    path = case_dir / "case.toml"
    if not path.is_file():
        fail(f"{path} is missing")
    with path.open("rb") as handle:
        config = tomllib.load(handle)
    unknown = set(config) - CASE_KEYS
    if unknown:
        fail(f"{path}: unknown keys {sorted(unknown)}")
    for entry in config.get("expected_differences", []):
        if not entry.get("path") or not entry.get("reason"):
            fail(f"{path}: every expected difference needs a path and a reason")
    return config


def case_paths(repo, case_dir, config):
    """Repo-relative paths of the request files and env files of a case."""
    case_rel = case_dir.resolve().relative_to(repo)

    def default(name):
        return case_rel / name if (case_dir / name).is_file() else None

    files = [Path(f) for f in config.get("files", [])] or [case_rel / "requests.http"]
    env_file = Path(config["env_file"]) if "env_file" in config else default("http-client.env.json")
    private = Path(config["private_env_file"]) if "private_env_file" in config else default("http-client.private.env.json")
    for path in [*files, env_file, private]:
        if path is not None and not (repo / path).is_file():
            fail(f"{case_dir.name}: {path} does not exist")
    return case_rel, files, env_file, private


def instrumentation(names, tool):
    """Two requests appended to the last file: collect the globals in a handler, then post them."""
    listed = json.dumps(names)
    return f"""

### {INSTRUMENTATION_PREFIX}collect globals
GET {{{{host}}}}/__health

> {{%
    var names = {listed};
    var out = {{}};
    for (var i = 0; i < names.length; i++) {{
        var value = client.global.get(names[i]);
        out[names[i]] = value === undefined ? null : value;
    }}
    client.global.set("{GLOBALS_VARIABLE}", JSON.stringify(out));
%}}

### {INSTRUMENTATION_PREFIX}post globals
POST {{{{host}}}}/__globals/{tool}
Content-Type: application/json

{{{{{GLOBALS_VARIABLE}}}}}
"""


def tool_argv(args, config, files, env_file, private):
    host = f"localhost:{args.port}"
    options = []
    if "env" in config:
        options += ["--env", config["env"]]
    if env_file:
        options += ["--env-file", str(env_file)]
    if private:
        options += ["--private-env-file", str(private)]
    options += ["-V", f"host=http://{host}", "-V", f"authority={host}"]
    for flag, key in (("-V", "variables"), ("-P", "private_variables")):
        for name, value in config.get(key, {}).items():
            options += [flag, f"{name}={value}"]
    paths = [str(f) for f in files]
    if args.tool == "relay":
        return [args.relay, "run", *paths, *options, "--report", "json", "--report-dir", "reports"]
    ijhttp = ["ijhttp"]
    if args.mode == "docker":
        ijhttp = ["docker", "run", "--rm", "-v", f"{args.out.resolve() / 'files'}:/workdir", "-w", "/workdir"]
        if platform.system() == "Linux":
            ijhttp += ["--add-host", "host.docker.internal:host-gateway"]
        ijhttp += [DOCKER_IMAGE, "-D"]
    return [*ijhttp, "--no-progress", "--report=reports", *options, *paths]


def cmd_prepare(args):
    repo = Path(args.repo).resolve()
    case_dir = Path(args.case).resolve()
    config = load_case(case_dir)
    case_rel, files, env_file, private = case_paths(repo, case_dir, config)
    target = args.out / "files"
    sources = {case_rel, *(p.parent for p in files), *(p.parent for p in (env_file, private) if p)}
    for source in sorted(sources):
        shutil.copytree(repo / source, target / source, dirs_exist_ok=True)
    names = config.get("globals", [])
    if names:
        with (target / files[-1]).open("a", encoding="utf-8") as handle:
            handle.write(instrumentation(names, args.tool))
    argv = tool_argv(args, config, files, env_file, private)
    (args.out / "argv").write_bytes(b"".join(a.encode() + b"\0" for a in argv))


# Echo server

def fetch(port, path, method="GET"):
    request = urllib.request.Request(f"http://127.0.0.1:{port}{path}", method=method)
    with urllib.request.urlopen(request, timeout=5) as response:
        return response.read()


def cmd_port(_args):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        print(sock.getsockname()[1])


def cmd_wait(args):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        try:
            if fetch(args.port, "/__health") == b"ok":
                return
        except OSError:
            time.sleep(0.05)
    fail(f"echo server on port {args.port} did not start")


def cmd_collect(args):
    (args.out / "runs.json").write_bytes(fetch(args.port, f"/__runs/{args.tool}"))
    (args.out / "globals.json").write_bytes(fetch(args.port, f"/__globals/{args.tool}"))


# Normalisation

def placeholders(text):
    for name, pattern in PLACEHOLDERS:
        text = pattern.sub(name, text)
    return text


def normalise_request(recorded):
    headers = {
        name: sorted(placeholders(v) for v in values)
        for name, values in recorded["headers"].items()
        if name not in VOLATILE_HEADERS
    }
    body = recorded["bodyText"]
    replaced = placeholders(body)
    digest = recorded["bodySha256"] if replaced == body else hashlib.sha256(replaced.encode()).hexdigest()
    return {
        "method": recorded["method"],
        "target": placeholders(recorded["target"]),
        "headers": dict(sorted(headers.items())),
        "bodySha256": digest,
    }


def junit_key(suite, name):
    """ijhttp's JUnit classname for a request key: every character outside [A-Za-z0-9_-] becomes `_`."""
    return f"{suite}#{re.sub(r'[^A-Za-z0-9_-]', '_', name)}"


INSTRUMENTATION_CLASS = junit_key("", INSTRUMENTATION_PREFIX).removeprefix("#")


def ijhttp_checks(report):
    if not report.is_file():
        return None
    entries = []
    for suite in ET.parse(report).getroot().iter("testsuite"):
        groups = {}
        for case in suite.iter("testcase"):
            groups.setdefault(case.get("classname", ""), []).append(case)
        for classname, cases in groups.items():
            name = classname.removeprefix("http.")
            if name.startswith(INSTRUMENTATION_CLASS):
                continue
            entry = {"request": f"{suite.get('name')}#{name}", "error": False, "handler": None, "tests": []}
            for case in cases:
                status = "failed" if case.find("failure") is not None or case.find("error") is not None else "passed"
                if case.get("name") == SYNTHETIC_RESPONSE:
                    entry["error"] = status == "failed"
                elif case.get("name") == SYNTHETIC_HANDLER:
                    entry["handler"] = status
                elif case.get("name") == SYNTHETIC_PRE_REQUEST:
                    if status == "failed":
                        entry["handler"] = status
                else:
                    entry["tests"].append({"name": case.get("name"), "status": status})
            entries.append(entry)
    return entries


def relay_key(result):
    file = result["file"]
    key = result["id"].removeprefix(f"{file}#")
    if key.isdigit():
        key = f"#{key}"
    return junit_key(Path(file).stem, key), key


def relay_checks(report):
    if not report.is_file():
        return None
    entries = []
    for result in json.loads(report.read_text())["results"]:
        request, key = relay_key(result)
        if key.startswith(INSTRUMENTATION_PREFIX):
            continue
        kind = (result.get("error") or {}).get("kind") or ""
        error = kind.startswith(EXIT_CODE_KINDS)
        checks = result.get("checks", [])
        handler_failed = kind.startswith("script.") or any(c["name"] == SYNTHETIC_HANDLER for c in checks)
        entries.append({
            "request": request,
            "error": error,
            "handler": None if error else ("failed" if handler_failed else "passed"),
            "tests": [{"name": c["name"], "status": c["status"]} for c in checks if c["name"] != SYNTHETIC_HANDLER],
        })
    return entries


def normalise(out, tool, config):
    reports = out / "files" / "reports"
    checks = ijhttp_checks(reports / "report.xml") if tool == "ijhttp" else relay_checks(reports / "report.json")
    return {
        "passed": (out / "exit").read_text().strip() == "0",
        "requests": [normalise_request(r) for r in json.loads((out / "runs.json").read_text())],
        "checks": checks if checks is not None else "<report missing>",
        "globals": json.loads((out / "globals.json").read_text()) if config.get("globals") else None,
    }


# Diff

HEADER_VALUES = re.compile(r"\.headers\.[^.\[]+$")


def differences(left, right, path=""):
    """Yields (path, ijhttp, relay) per leaf that differs. Header value groups are compared as a whole."""
    if isinstance(left, dict) and isinstance(right, dict):
        for key in sorted(set(left) | set(right)):
            yield from differences(left.get(key, "<absent>"), right.get(key, "<absent>"), f"{path}.{key}" if path else key)
    elif isinstance(left, list) and isinstance(right, list) and not HEADER_VALUES.search(path):
        for index in range(max(len(left), len(right))):
            a = left[index] if index < len(left) else "<absent>"
            b = right[index] if index < len(right) else "<absent>"
            yield from differences(a, b, f"{path}[{index}]")
    elif left != right:
        yield path, left, right


def pattern(path):
    return re.compile(re.escape(path).replace(r"\[\*\]", r"\[\d+\]") + r"(?:$|[.\[])")


def show(value):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
    return text if len(text) <= 200 else text[:197] + "..."


def cmd_compare(args):
    case_dir = Path(args.case)
    config = load_case(case_dir)
    work = args.work
    sides = {}
    for tool in TOOLS:
        out = work / tool
        sides[tool] = normalise(out, tool, config)
        (work / f"{tool}.normalized.json").write_text(json.dumps(sides[tool], indent=2, ensure_ascii=False) + "\n")
    name = case_dir.name
    status, lines = judge(config, sides["ijhttp"], sides["relay"])
    (work / "status").write_text(status + "\n")
    print(f"{status.upper():<11} {name}")
    for line in lines:
        print(line)


def judge(config, ijhttp, relay, shared=()):
    """Classifies the differences. Equal differences at several indexes are printed once with a count.

    `shared` expected differences apply like the case's own but are not noted when they do not occur.
    """
    own = config.get("expected_differences", [])
    expected = [(e, pattern(e["path"])) for e in [*own, *shared]]
    groups = {}
    for path, left, right in differences(ijhttp, relay):
        match = next((e for e, p in expected if p.match(path)), None)
        key = (re.sub(r"\[\d+\]", "[*]", path), show(left), show(right), match and match["path"])
        groups.setdefault(key, []).append(path)
    lines, unexpected, used = [], False, set()
    for (generic, left, right, match), paths in groups.items():
        where = paths[0] if len(paths) == 1 else f"{generic} ({len(paths)}x)"
        if match is None:
            unexpected = True
            lines += [f"  {where}", f"    ijhttp: {left}", f"    relay:  {right}"]
        else:
            used.add(match)
            reason = next(e["reason"] for e, _ in expected if e["path"] == match)
            lines.append(f"  expected {where}: {reason}")
    for entry in own:
        if entry["path"] not in used:
            lines.append(f"  note: expected difference {entry['path']} did not occur")
    if unexpected:
        return "failed", lines
    return ("expected" if used else "passed"), lines


# CLI cases (conformance/cli-cases): same argv for both binaries, compare exit status and JUnit report

CLI_CASE_KEYS = {"description", "args", "relay_args", "exit", "mkdir", "expected_differences"}
CLI_SHARED = "expected.toml"
CLI_BINARIES = {"ijhttp": ["ijhttp"], "relay": ["{relay}", "run"]}


def load_cli_case(case_dir):
    path = case_dir / "case.toml"
    if not path.is_file():
        fail(f"{path} is missing")
    with path.open("rb") as handle:
        config = tomllib.load(handle)
    unknown = set(config) - CLI_CASE_KEYS
    if unknown:
        fail(f"{path}: unknown keys {sorted(unknown)}")
    if not config.get("args") or "{bin}" not in config["args"]:
        fail(f"{path}: args must be a list that contains {{bin}}")
    for entry in config.get("expected_differences", []):
        if not entry.get("path") or not entry.get("reason"):
            fail(f"{path}: every expected difference needs a path and a reason")
    return config


def cli_argv(args, config):
    template = config.get("relay_args", config["args"]) if args.tool == "relay" else config["args"]
    values = {"host": f"http://localhost:{args.port}", "closed": f"http://localhost:{args.closed_port}"}
    argv = []
    for arg in template:
        if arg == "{bin}":
            argv += [b.replace("{relay}", args.relay) for b in CLI_BINARIES[args.tool]]
        else:
            argv.append(arg.format(**values))
    return argv


def cmd_cli_prepare(args):
    case_dir = Path(args.case).resolve()
    config = load_cli_case(case_dir)
    target = args.out / "files"
    shutil.copytree(case_dir, target, ignore=shutil.ignore_patterns("case.toml"))
    for name in config.get("mkdir", []):
        (target / name).mkdir(parents=True, exist_ok=True)
    before = sorted(str(p.relative_to(target)) for p in target.rglob("*"))
    (args.out / "before.json").write_text(json.dumps(before))
    (args.out / "argv").write_bytes(b"".join(a.encode() + b"\0" for a in cli_argv(args, config)))


def junit_request(tool, suite, case):
    """(request key, request-level outcome or None) of one testcase in either tool's JUnit."""
    classname = case.get("classname", "")
    problem = case.find("failure") if case.find("failure") is not None else case.find("error")
    if tool == "ijhttp":
        key = f"{suite.get('name')}#{classname.removeprefix('http.')}"
        if case.get("name") in (SYNTHETIC_RESPONSE, SYNTHETIC_VALIDATION):
            return key, "error" if problem is not None else "sent"
        if case.get("name") == SYNTHETIC_HANDLER:
            return key, "handler-failed" if problem is not None else "sent"
        if case.get("name") == SYNTHETIC_PRE_REQUEST:
            return key, "handler-failed" if problem is not None else None
        return key, None
    file, _, name = classname.partition("#")
    key = junit_key(Path(file).stem, f"#{name}" if name.isdigit() else name)
    if case.get("name") == SYNTHETIC_RESPONSE:
        return key, "error" if problem is not None else "sent"
    kind = problem.get("type", "") if problem is not None else ""
    if kind.startswith(EXIT_CODE_KINDS):
        return key, "error"
    if kind.startswith("script."):
        return key, "handler-failed"
    return key, None


def junit_structure(tool, report):
    root = ET.parse(report).getroot()
    suites = list(root.iter("testsuite"))
    requests = {}
    for suite in suites:
        for case in suite.iter("testcase"):
            key, outcome = junit_request(tool, suite, case)
            entry = requests.setdefault(key, {"outcome": "sent", "tests": []})
            if outcome is None:
                failed = case.find("failure") is not None or case.find("error") is not None
                entry["tests"].append({"name": case.get("name"), "status": "failed" if failed else "passed"})
            elif outcome != "sent":
                entry["outcome"] = outcome
    return {
        "suiteNames": [s.get("name") for s in suites],
        "classnames": sorted({c.get("classname") for c in root.iter("testcase")}),
        "totals": {k: sum(int(s.get(k, 0)) for s in suites) for k in ("tests", "failures", "errors")},
        "failedTests": sum(t["status"] == "failed" for r in requests.values() for t in r["tests"]),
        "requests": requests,
    }


def cli_normalise(out, tool):
    files = out / "files"
    before = set(json.loads((out / "before.json").read_text()))
    created = sorted(
        str(p.relative_to(files)) for p in files.rglob("*") if p.is_file() and str(p.relative_to(files)) not in before
    )
    code = int((out / "exit").read_text().strip())
    xml = [name for name in created if name.endswith(".xml")]
    return {
        "exit": {"zero": code == 0, "code": code},
        "report": {"files": created, "junit": junit_structure(tool, files / xml[0]) if xml else None},
    }


def cmd_cli_compare(args):
    case_dir = Path(args.case)
    config = load_cli_case(case_dir)
    shared_path = case_dir.parent / CLI_SHARED
    shared = []
    if shared_path.is_file():
        with shared_path.open("rb") as handle:
            shared = tomllib.load(handle).get("expected_differences", [])
    sides = {}
    for tool in TOOLS:
        sides[tool] = cli_normalise(args.work / tool, tool)
        (args.work / f"{tool}.normalized.json").write_text(json.dumps(sides[tool], indent=2) + "\n")
    status, lines = judge(config, sides["ijhttp"], sides["relay"], shared)
    for tool, want in config.get("exit", {}).items():
        got = sides[tool]["exit"]["code"]
        if got != want:
            status = "failed"
            lines.append(f"  exit code of {tool}: expected {want}, got {got}")
    (args.work / "status").write_text(status + "\n")
    codes = " ".join(f"{t}={sides[t]['exit']['code']}" for t in TOOLS)
    print(f"{status.upper():<11} {case_dir.name}  ({codes})")
    for line in lines:
        print(line)


def cmd_summary(args):
    counts = {"passed": 0, "expected": 0, "failed": 0}
    for status_file in sorted(args.work.glob("*/status")):
        counts[status_file.read_text().strip()] += 1
    total = sum(counts.values())
    print(
        f"\nconformance: {counts['passed']} passed, {counts['failed']} failed, "
        f"{counts['expected']} expected-diff ({total} cases)"
    )
    print(f"work directory: {args.work}")
    sys.exit(0 if total and counts["failed"] == 0 else 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("port").set_defaults(run=cmd_port)
    prepare = sub.add_parser("prepare")
    prepare.add_argument("--repo", required=True)
    prepare.add_argument("--case", required=True)
    prepare.add_argument("--tool", choices=TOOLS, required=True)
    prepare.add_argument("--out", type=Path, required=True)
    prepare.add_argument("--port", type=int, required=True)
    prepare.add_argument("--mode", choices=("local", "docker"), default="local")
    prepare.add_argument("--relay", required=True)
    prepare.set_defaults(run=cmd_prepare)
    wait = sub.add_parser("wait")
    wait.add_argument("--port", type=int, required=True)
    wait.set_defaults(run=cmd_wait)
    collect = sub.add_parser("collect")
    collect.add_argument("--port", type=int, required=True)
    collect.add_argument("--tool", choices=TOOLS, required=True)
    collect.add_argument("--out", type=Path, required=True)
    collect.set_defaults(run=cmd_collect)
    compare = sub.add_parser("compare")
    compare.add_argument("--case", required=True)
    compare.add_argument("--work", type=Path, required=True)
    compare.set_defaults(run=cmd_compare)
    cli_prepare = sub.add_parser("cli-prepare")
    cli_prepare.add_argument("--case", required=True)
    cli_prepare.add_argument("--tool", choices=TOOLS, required=True)
    cli_prepare.add_argument("--out", type=Path, required=True)
    cli_prepare.add_argument("--port", type=int, required=True)
    cli_prepare.add_argument("--closed-port", type=int, required=True)
    cli_prepare.add_argument("--relay", required=True)
    cli_prepare.set_defaults(run=cmd_cli_prepare)
    cli_compare = sub.add_parser("cli-compare")
    cli_compare.add_argument("--case", required=True)
    cli_compare.add_argument("--work", type=Path, required=True)
    cli_compare.set_defaults(run=cmd_cli_compare)
    summary = sub.add_parser("summary")
    summary.add_argument("--work", type=Path, required=True)
    summary.set_defaults(run=cmd_summary)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
