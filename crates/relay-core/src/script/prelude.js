// Handler API for one response or pre-request handler (`input.phase`). Evaluated once per
// fresh context; returns the host hooks that runtime.rs drives.
(function (input, now, makeXml, cryptoHost) {
  "use strict";

  const preRequest = input.phase === "pre";

  // Captured before the handler runs: report() must not call anything the handler can replace.
  const { stringify, parse } = JSON;
  const { create, keys } = Object;
  const isArray = Array.isArray;

  // Globals are kept as JSON text in a prototype-free record, so reporting them runs no user code.
  function textOf(value) {
    if (value === undefined) return "null";
    const text = stringify(value);
    // Functions and symbols have no JSON form; parsing rejects them as before.
    parse(text);
    return text;
  }

  function globalsOf(values) {
    const record = create(null);
    const names = keys(values);
    for (let i = 0; i < names.length; i++) {
      record[names[i]] = stringify(values[names[i]]);
    }
    return record;
  }

  // Keyed by lowercase name; insertion order is the order headers are added to requests.
  function headersOf(pairs) {
    const record = create(null);
    for (let i = 0; i < pairs.length; i++) {
      record[pairs[i][0].toLowerCase()] = { name: pairs[i][0], value: pairs[i][1] };
    }
    return record;
  }

  function recordOf(values) {
    const record = create(null);
    const names = keys(values);
    for (let i = 0; i < names.length; i++) {
      record[names[i]] = values[names[i]];
    }
    return record;
  }

  const state = {
    registered: [],
    tests: [],
    logs: [],
    globals: globalsOf(input.globals),
    variables: globalsOf(input.variables || {}),
    headers: headersOf(input.globalHeaders),
    bodyFailure: null,
    timerFailure: null,
    unsupported: null,
    done: false,
  };

  const outOfMemory = { kind: "exception", message: "InternalError: out of memory", line: null };

  class AssertionError extends Error {
    constructor(message) {
      super(message);
      this.name = "AssertionError";
    }
  }

  // Thrown by client.exit(); stops the handler body without failing it.
  class ExitError extends Error {
    constructor() {
      super("Exit from script");
      this.name = "ExitError";
    }
  }

  class UnsupportedApiError extends Error {
    constructor(member) {
      super(member + " is not supported by relay yet");
      this.name = "UnsupportedApiError";
    }
  }

  function lineOf(error) {
    const match = /relay-handler\.js:(\d+)/.exec(String(error.stack || ""));
    return match ? Number(match[1]) : null;
  }

  function describe(error) {
    if (!(error instanceof Error)) {
      return { kind: "exception", message: String(error), line: null };
    }
    if (error instanceof AssertionError) {
      return { kind: "assert", message: error.message, line: lineOf(error) };
    }
    if (error instanceof ExitError) {
      return { kind: "exit", message: error.message, line: lineOf(error) };
    }
    if (error instanceof UnsupportedApiError) {
      return { kind: "unsupported", message: error.message, line: lineOf(error) };
    }
    return { kind: "exception", message: String(error), line: lineOf(error) };
  }

  // Recorded before throwing, so a try/catch in the handler cannot hide it.
  function unsupported(member) {
    const error = new UnsupportedApiError(member);
    if (state.unsupported === null) {
      state.unsupported = describe(error);
    }
    throw error;
  }

  function stub(target, prefix, names) {
    for (const name of names) {
      Object.defineProperty(target, name, {
        get() {
          return unsupported(prefix + name);
        },
        enumerable: true,
        configurable: true,
      });
    }
  }

  function format(values) {
    return values
      .map((value) => {
        if (typeof value === "string") return value;
        if (value === undefined || typeof value === "function" || value instanceof Error) {
          return String(value);
        }
        return JSON.stringify(value) ?? String(value);
      })
      .join(" ");
  }

  const timers = new Map();
  let nextTimerId = 1;

  function setTimeout(callback, delay, ...args) {
    const id = nextTimerId++;
    timers.set(id, { due: now() + Math.max(0, Number(delay) || 0), callback, args });
    return id;
  }

  function clearTimeout(id) {
    timers.delete(id);
  }

  function sleep(ms) {
    return new Promise((resolve) => setTimeout(resolve, ms));
  }

  const global = {
    set(name, value) {
      state.globals[String(name)] = textOf(value);
    },
    get(name) {
      const key = String(name);
      return key in state.globals ? parse(state.globals[key]) : undefined;
    },
    isEmpty() {
      return keys(state.globals).length === 0;
    },
    clear(name) {
      delete state.globals[String(name)];
    },
    clearAll() {
      state.globals = create(null);
    },
    // Not transactional in ijhttp: kept when the handler fails or exits, untouched by clearAll.
    headers: {
      set(name, value) {
        const key = String(name);
        delete state.headers[key.toLowerCase()];
        state.headers[key.toLowerCase()] = { name: key, value: String(value) };
      },
      clear(name) {
        delete state.headers[String(name).toLowerCase()];
      },
    },
  };

  // A pre-request handler has no tests: ijhttp defines only `global` and `log` there.
  const client = preRequest
    ? {
      log(...values) {
        state.logs.push(format(values));
      },
      global,
    }
    : {
      test(name, fn) {
        state.registered.push({ name: String(name), fn });
      },
      assert(condition, message) {
        if (!condition) {
          throw new AssertionError(message === undefined ? "Assert failed" : String(message));
        }
      },
      log(...values) {
        state.logs.push(format(values));
      },
      exit() {
        throw new ExitError();
      },
      global,
    };
  stub(client, "client.", ["variables"]);

  function headerValues(name) {
    const wanted = String(name).toLowerCase();
    return (input.headers || []).filter(([key]) => key.toLowerCase() === wanted).map(([, value]) => value);
  }

  const headers = {
    valueOf(name) {
      const values = headerValues(name);
      return values.length > 0 ? values[0] : null;
    },
    valuesOf(name) {
      return headerValues(name);
    },
  };

  function contentType() {
    const [essence, ...params] = (headers.valueOf("content-type") || "").split(";");
    const charset = params
      .map((param) => param.trim())
      .find((param) => param.toLowerCase().startsWith("charset="));
    return {
      mimeType: essence.trim(),
      charset: charset ? charset.slice("charset=".length).replace(/^"|"$/g, "") : "",
    };
  }

  function isJson(mimeType) {
    const essence = mimeType.toLowerCase();
    return essence === "application/json" || (essence.startsWith("application/") && essence.endsWith("+json"));
  }

  function isXml(mimeType) {
    const essence = mimeType.toLowerCase();
    return essence === "application/xml" || essence === "text/xml" || essence.endsWith("+xml");
  }

  const parseXml = makeXml(unsupported);

  function parseBody(text, mimeType) {
    try {
      if (isJson(mimeType)) return JSON.parse(text);
      if (isXml(mimeType)) return parseXml(text);
    } catch (error) {
      // Invalid JSON or XML stays text.
    }
    return text;
  }

  function responseApi() {
    const type = contentType();
    const response = {
      status: input.status,
      headers,
      contentType: type,
      body: parseBody(input.body, type.mimeType),
    };
    stub(response, "response.", ["cookies", "cookiesByName"]);
    return response;
  }

  const environment = recordOf(input.environment);
  const request = {
    method: input.method,
    environment: {
      get(name) {
        const key = String(name);
        return key in environment ? environment[key] : null;
      },
    },
  };
  if (preRequest) {
    // Raw is the text as written, substituted what could be resolved before the handler ran.
    const [urlRaw, urlSubstituted] = input.url;
    const [bodyRaw, bodySubstituted] = input.body;
    const header = ([name, raw, substituted]) => ({
      name,
      getRawValue() {
        return raw;
      },
      tryGetSubstitutedValue() {
        return substituted;
      },
    });
    Object.assign(request, {
      url: {
        getRaw() {
          return urlRaw;
        },
        tryGetSubstituted() {
          return urlSubstituted;
        },
      },
      body: {
        getRaw() {
          return bodyRaw;
        },
        tryGetSubstituted() {
          return bodySubstituted;
        },
      },
      headers: {
        all() {
          return input.requestHeaders.map(header);
        },
        findByName(name) {
          const wanted = String(name).toLowerCase();
          const found = input.requestHeaders.find(([given]) => given.toLowerCase() === wanted);
          return found ? header(found) : null;
        },
      },
      variables: {
        set(name, value) {
          state.variables[String(name)] = textOf(value);
        },
        get(name) {
          const key = String(name);
          return key in state.variables ? parse(state.variables[key]) : undefined;
        },
      },
    });
    stub(request, "request.", ["iteration", "templateValue"]);
  } else {
    // Read-only, as in ijhttp: no `set`, `null` for names the pre-request handlers did not set,
    // the same object on every call, and a value set to null or undefined reads as "null".
    const requestVariables = recordOf(input.requestVariables || {});
    request.variables = {
      get(name) {
        const key = String(name);
        if (!(key in requestVariables)) return null;
        return requestVariables[key] === null ? "null" : requestVariables[key];
      },
    };
    stub(request, "request.", ["url", "body", "headers", "iteration", "templateValue"]);
  }

  // Bytes travel as hex between here and crypto.rs; failures throw in the handler's frame.
  function cryptoApi() {
    function host(name, ...args) {
      const [status, ...values] = cryptoHost[name](...args);
      if (status !== "ok") throw new Error(values[0]);
      return values;
    }
    function bytes(kind, value, option) {
      if (value === null || value === undefined) {
        throw new Error("non-nullable value is null or undefined");
      }
      return host("decode", kind, String(value), option)[0];
    }
    const encoding = (value) => (value === null || value === undefined ? "" : String(value));
    const url = (urlSafe) => (urlSafe ? "url" : "");
    function builder(algorithm, key) {
      let data = "";
      const self = {
        updateWithText(text, charset) {
          data += bytes("text", text, encoding(charset));
          return self;
        },
        updateWithHex(hex) {
          data += bytes("hex", hex, "");
          return self;
        },
        updateWithBase64(text, urlSafe) {
          data += bytes("base64", text, url(urlSafe));
          return self;
        },
        // Like Java's MessageDigest, a builder starts over after digest().
        digest() {
          const [hex, base64, base64Url] = host("digest", algorithm, key, data);
          data = "";
          return {
            toHex() {
              return hex;
            },
            toBase64(urlSafe) {
              return urlSafe ? base64Url : base64;
            },
          };
        },
      };
      return self;
    }
    function secret(algorithm) {
      return {
        withTextSecret(text, charset) {
          return builder(algorithm, bytes("text", text, encoding(charset)));
        },
        withHexSecret(hex) {
          return builder(algorithm, bytes("hex", hex, ""));
        },
        withBase64Secret(text, urlSafe) {
          return builder(algorithm, bytes("base64", text, url(urlSafe)));
        },
      };
    }
    const api = {
      hmac: {},
      randomUUID() {
        return cryptoHost.uuid();
      },
    };
    for (const algorithm of ["sha1", "sha256", "sha384", "sha512", "md5"]) {
      api[algorithm] = () => builder(algorithm, null);
      api.hmac[algorithm] = () => secret(algorithm);
    }
    stub(api, "crypto.", ["subtle"]);
    return api;
  }

  const step = /^(?:\.([A-Za-z_$][\w$-]*)|\[(\d+)\]|\['([^']*)'\]|\["([^"]*)"\])/;

  function parsePath(path) {
    if (path[0] !== "$") unsupported("jsonPath expression " + path);
    const steps = [];
    let rest = path.slice(1);
    while (rest.length > 0) {
      const match = step.exec(rest);
      if (!match) unsupported("jsonPath expression " + path);
      steps.push(match[2] !== undefined ? Number(match[2]) : match[1] ?? match[3] ?? match[4]);
      rest = rest.slice(match[0].length);
    }
    return steps;
  }

  function jsonPath(value, expression) {
    const path = String(expression);
    let current = value;
    for (const key of parsePath(path)) {
      if (current === null || typeof current !== "object" || !(key in current)) {
        throw new Error("No results for path: " + path);
      }
      current = current[key];
    }
    return current;
  }

  const api = { client, request, jsonPath, sleep, setTimeout, clearTimeout };
  if (preRequest) {
    api.crypto = cryptoApi();
  } else {
    api.response = responseApi();
  }
  for (const [name, value] of Object.entries(api)) {
    globalThis[name] = value;
  }
  globalThis.console = { log: client.log };
  if (!preRequest) {
    // ijhttp 2025.2 has no crypto in response handlers.
    stub(globalThis, "", ["crypto"]);
  }

  // JSON for the records the prelude builds itself; never consults `toJSON` or prototype methods.
  function encode(value) {
    if (value === null || typeof value !== "object") {
      return stringify(value) ?? "null";
    }
    let out = "";
    if (isArray(value)) {
      for (let i = 0; i < value.length; i++) {
        out += (i > 0 ? "," : "") + encode(value[i]);
      }
      return "[" + out + "]";
    }
    const names = keys(value);
    for (let i = 0; i < names.length; i++) {
      out += (i > 0 ? "," : "") + stringify(names[i]) + ":" + encode(value[names[i]]);
    }
    return "{" + out + "}";
  }

  async function runTests() {
    for (const test of state.registered) {
      try {
        await test.fn();
        state.tests.push({ name: test.name, failure: null });
      } catch (error) {
        const { message, line } = describe(error);
        state.tests.push({ name: test.name, failure: { message, line } });
      }
    }
  }

  return {
    start(body) {
      body.then(
        () => runTests().then(() => {
          state.done = true;
        }),
        (error) => {
          // Set without allocating first: describing an out-of-memory error can fail itself.
          state.done = true;
          state.bodyFailure = outOfMemory;
          state.bodyFailure = describe(error);
        },
      );
    },
    fail(error) {
      state.bodyFailure = describe(error);
      state.done = true;
    },
    nextDue() {
      let earliest = -1;
      for (const timer of timers.values()) {
        if (earliest < 0 || timer.due < earliest) earliest = timer.due;
      }
      return earliest;
    },
    fireDue() {
      const time = now();
      const due = [...timers.entries()]
        .filter(([, timer]) => timer.due <= time)
        .sort(([a, x], [b, y]) => x.due - y.due || a - b);
      for (const [id, timer] of due) {
        timers.delete(id);
        try {
          timer.callback(...timer.args);
        } catch (error) {
          state.timerFailure ??= describe(error);
        }
      }
    },
    report() {
      const names = keys(state.globals);
      let globals = "";
      for (let i = 0; i < names.length; i++) {
        globals += (i > 0 ? "," : "") + stringify(names[i]) + ":" + state.globals[names[i]];
      }
      const variableNames = keys(state.variables);
      let variables = "";
      for (let i = 0; i < variableNames.length; i++) {
        variables += (i > 0 ? "," : "") + stringify(variableNames[i]) + ":" + state.variables[variableNames[i]];
      }
      const headerNames = keys(state.headers);
      let headers = "";
      for (let i = 0; i < headerNames.length; i++) {
        const header = state.headers[headerNames[i]];
        headers += (i > 0 ? "," : "") + "[" + stringify(header.name) + "," + stringify(header.value) + "]";
      }
      return "{" +
        '"done":' + encode(state.done) +
        ',"tests":' + encode(state.tests) +
        ',"logs":' + encode(state.logs) +
        ',"bodyFailure":' + encode(state.bodyFailure ?? state.timerFailure) +
        ',"unsupported":' + encode(state.unsupported) +
        ',"headers":[' + headers + "]" +
        ',"variables":{' + variables + "}" +
        ',"globals":{' + globals + "}}";
    },
  };
})
