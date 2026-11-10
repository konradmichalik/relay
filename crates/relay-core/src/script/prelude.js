// Handler API for one response handler. Evaluated once per fresh context;
// returns the host hooks that runtime.rs drives.
(function (input, now, makeXml) {
  "use strict";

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

  const client = {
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
    return input.headers.filter(([key]) => key.toLowerCase() === wanted).map(([, value]) => value);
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

  const type = contentType();
  const response = {
    status: input.status,
    headers,
    contentType: type,
    body: parseBody(input.body, type.mimeType),
  };
  stub(response, "response.", ["cookies", "cookiesByName"]);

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
  stub(request, "request.", [
    "url", "body", "headers", "variables", "iteration", "templateValue",
  ]);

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

  const api = { client, response, request, jsonPath, sleep, setTimeout, clearTimeout };
  for (const [name, value] of Object.entries(api)) {
    globalThis[name] = value;
  }
  globalThis.console = { log: client.log };
  stub(globalThis, "", ["crypto"]);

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
        ',"globals":{' + globals + "}}";
    },
  };
})
