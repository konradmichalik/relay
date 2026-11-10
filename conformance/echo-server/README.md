# relay-echo-server

HTTP server used by the conformance suite and by the fixtures. It answers every request with a JSON description of what it received and records requests per run, so that what `ijhttp` and `relay` actually sent can be compared (see `docs/implementation.md` §8).

## Running

```bash
cargo run -p relay-echo-server -- --port 8787              # binds 127.0.0.1
cargo run -p relay-echo-server -- --port 8787 --bind 0.0.0.0  # reachable from Docker (ijhttp image)
cargo run -p relay-echo-server -- --port 8787 --record-all ijhttp  # record without the run header
```

Defaults: port `8787` (or `ECHO_PORT`), bind address `127.0.0.1`, no `--record-all`.

## Echo response

Any method and path not starting with `/__` is echoed with status `200` and `Content-Type: application/json`:

```json
{
  "method": "POST",
  "target": "/api/books?limit=2",
  "path": "/api/books",
  "query": { "limit": ["2"] },
  "headers": { "content-type": ["application/json"], "x-custom": ["a", "b"] },
  "body": { "title": "Dune" },
  "bodyText": "{\"title\": \"Dune\"}",
  "bodySha256": "…"
}
```

- `target` is the request target exactly as received (not decoded, not normalised). Limit: hyper rejects targets containing an unencoded space, `"`, `<`, `>`, `` ` `` or `^` with `400` before the echo sees them; such requests are neither echoed nor recorded.
- Keys of `headers` are sorted by name; values of one name keep their received order.
- `headers`: names lowercased, values in received order, repeated headers as several entries.
- `body` is the parsed JSON when the request `Content-Type` is JSON and the body parses, otherwise `null`. `bodyText` is the body as UTF-8 (lossy), `""` for no body.

## Control parameters

Query parameters starting with `__` control the response and are not part of `query` in the echo:

| Parameter | Effect |
|---|---|
| `__status=201` | Response status |
| `__delay=250` | Wait this many milliseconds before responding |
| `__header=Name:Value` | Add a response header, repeatable |
| `__body=<url-encoded text>` | Respond with exactly this body instead of the echo JSON; `Content-Type` is `application/json` when it parses as JSON, else `text/plain` |

## Recording

Every echoed request whose headers contain `X-Conformance-Run: <run id>` is recorded under that run id, in arrival order. With `--record-all <run id>`, echoed requests without that header are recorded under the given run id; the header still wins when present.

| Endpoint | Effect |
|---|---|
| `GET /__runs/<id>` | JSON array of the recorded echo objects for that run |
| `DELETE /__runs/<id>` | Forget the run |
| `POST /__globals/<id>` | Store the JSON body as the globals reported for that run (replaces earlier ones) |
| `GET /__globals/<id>` | The stored globals, `{}` if none |
| `GET /__health` | `200`, body `ok` |

`/__` endpoints are never recorded. State lives in memory only.
