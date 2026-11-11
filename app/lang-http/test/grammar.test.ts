import { describe, expect, test } from 'vitest';
import { errorCount, parse, shape, texts } from './helpers.js';

describe('blocks and prelude', () => {
  test('separator with title and a named request', () => {
    expect(shape('### Login\n# @name login\nGET /x\n')).toBe(
      'Block(Separator(SeparatorMark,RequestTitle),Directive(DirectiveMark,DirectiveName,RequestName),'
        + 'Request(RequestLine(Method(ReadMethod),Url(UrlText))))',
    );
    expect(texts('### Login\n# @name login\nGET /x\n', 'RequestTitle')).toEqual(['Login']);
  });

  test('name forms with `//` and `=`', () => {
    expect(texts('// @name = first\nGET /a\n', 'RequestName')).toEqual(['first']);
    expect(texts('# @name=second\nGET /a\n', 'RequestName')).toEqual(['second']);
  });

  test('other directives keep their value', () => {
    const text = '# @no-redirect\n# @timeout 5s\nGET /x\n';
    expect(texts(text, 'DirectiveName')).toEqual(['@no-redirect', '@timeout']);
    expect(texts(text, 'DirectiveValue')).toEqual(['5s']);
  });

  test('comments with # and //, unknown @ words stay comments', () => {
    const text = '# one\n// two\n# @unknown thing\nGET /x\n';
    expect(texts(text, 'LineComment')).toEqual(['# one', '// two', '# @unknown thing']);
  });

  test('in-place variable with a variable in its value', () => {
    expect(shape('@base = {{host}}/api\nGET {{base}}/x\n')).toBe(
      'VariableDefinition(VariableDefinitionName,VariableValue(Variable,ValueText)),'
        + 'Request(RequestLine(Method(ReadMethod),Url(Variable,UrlText)))',
    );
  });

  test('`###` without a title and several blocks', () => {
    const text = 'GET /a\n\n###\nGET /b\n\n### Third\nGET /c\n';
    expect(texts(text, 'Request')).toHaveLength(3);
    expect(texts(text, 'Block')).toHaveLength(2);
  });
});

describe('request line', () => {
  test('method tiers by effect', () => {
    const methods = ['GET', 'HEAD', 'OPTIONS', 'POST', 'PUT', 'PATCH', 'DELETE'];
    const terms = methods.map((method) => shape(`${method} /x`).match(/Method\((\w+)\)/)?.[1]);
    expect(terms).toEqual([
      'ReadMethod', 'ReadMethod', 'ReadMethod', 'WriteMethod', 'WriteMethod', 'WriteMethod', 'DestructiveMethod',
    ]);
  });

  test('HTTP version is split from the URL', () => {
    expect(shape('GET https://a.test/x?q=a b HTTP/1.1\n')).toBe(
      'Request(RequestLine(Method(ReadMethod),Url(UrlText),HttpVersion))',
    );
    expect(texts('GET https://a.test/x?q=a b HTTP/1.1\n', 'UrlText')).toEqual(['https://a.test/x?q=a b']);
  });

  test('short form GET: URL only, also starting with a variable', () => {
    expect(shape('https://a.test/x\n')).toBe('Request(RequestLine(Url(UrlText)))');
    expect(shape('{{host}}/x\n')).toBe('Request(RequestLine(Url(Variable,UrlText)))');
  });

  test('a lone uppercase word is a method only if it is known', () => {
    expect(shape('GET')).toBe('Request(RequestLine(Method(ReadMethod)))');
    expect(shape('FOO')).toBe('Request(RequestLine(Url(UrlText)))');
  });

  test('indented continuation lines extend the URL', () => {
    const text = 'GET {{host}}/search\n    ?q=harbour\n    &limit={{n}}\nAccept: */*\n';
    expect(shape(text)).toBe(
      'Request(RequestLine(Method(ReadMethod),Url(Variable,UrlText,UrlText,UrlText,Variable)),'
        + 'Header(HeaderName,HeaderValue(HeaderValueText)))',
    );
  });
});

describe('headers and body', () => {
  test('headers with variables, a comment between them', () => {
    const text = 'GET /x\nAuthorization: Bearer {{token}}\n# note\nX-Id: {{$uuid}}\n';
    expect(shape(text)).toBe(
      'Request(RequestLine(Method(ReadMethod),Url(UrlText)),'
        + 'Header(HeaderName,HeaderValue(HeaderValueText,Variable)),LineComment,'
        + 'Header(HeaderName,HeaderValue(Variable)))',
    );
    expect(texts(text, 'Variable')).toEqual(['{{token}}', '{{$uuid}}']);
  });

  test('a header line without colon is still a header name', () => {
    expect(shape('GET /x\nNoColonHere\n')).toBe(
      'Request(RequestLine(Method(ReadMethod),Url(UrlText)),Header(HeaderName))',
    );
  });

  test('JSON body with variables in strings and as values', () => {
    const text = 'POST /x\nContent-Type: application/json\n\n{\n  "user": "{{user}}",\n  "n": {{n}}\n}\n';
    expect(shape(text)).toBe(
      'Request(RequestLine(Method(WriteMethod),Url(UrlText)),Header(HeaderName,HeaderValue(HeaderValueText)),'
        + 'HeaderEnd,Body(BodyText,Variable,BodyText,Variable,BodyText))',
    );
    expect(texts(text, 'Body')).toEqual(['{\n  "user": "{{user}}",\n  "n": {{n}}\n}']);
  });

  test('comment lines after the blank line are body text', () => {
    expect(texts('POST /x\n\n# not a comment\n', 'BodyText')).toEqual(['# not a comment']);
  });

  test('body from files: `< path` and `<@ path`', () => {
    const text = 'POST /x\n\n< ./body.json\n<@ ./{{name}}.json\n';
    expect(shape(text)).toBe(
      'Request(RequestLine(Method(WriteMethod),Url(UrlText)),HeaderEnd,'
        + 'Body(FileInclude(IncludeMark,FilePath(PathText)),FileInclude(IncludeMark,FilePath(PathText,Variable,PathText))))',
    );
  });

  test('`<root>` is XML body text, not a file include', () => {
    expect(texts('POST /x\n\n<root>\n  <a/>\n</root>\n', 'BodyText')).toEqual(['<root>\n  <a/>\n</root>']);
  });

  test('multipart parts with boundaries and part headers', () => {
    const text = [
      'POST /upload',
      'Content-Type: multipart/form-data; boundary=WebAppBoundary',
      '',
      '--WebAppBoundary',
      'Content-Disposition: form-data; name="title"',
      '',
      'Harbour {{n}}',
      '--WebAppBoundary',
      'Content-Disposition: form-data; name="file"; filename="a.json"',
      '',
      '< ./a.json',
      '--WebAppBoundary--',
      '',
    ].join('\n');
    expect(shape(text)).toBe(
      'Request(RequestLine(Method(WriteMethod),Url(UrlText)),Header(HeaderName,HeaderValue(HeaderValueText)),HeaderEnd,'
        + 'Body(MultipartBoundary,Header(HeaderName,HeaderValue(HeaderValueText)),HeaderEnd,BodyText,Variable,'
        + 'MultipartBoundary,Header(HeaderName,HeaderValue(HeaderValueText)),HeaderEnd,'
        + 'FileInclude(IncludeMark,FilePath(PathText)),MultipartBoundary))',
    );
  });
});

describe('handlers and redirects', () => {
  test('response handler script, file and redirects', () => {
    const text = 'GET /x\n\n> {%\n  client.test("ok", () => {});\n%}\n> ./check.js\n>> out.json\n>>! {{dir}}/out.json\n';
    expect(shape(text)).toBe(
      'Request(RequestLine(Method(ReadMethod),Url(UrlText)),HeaderEnd,'
        + 'ResponseHandler(ResponseMark,ScriptBlock(ScriptOpen,ScriptCode,ScriptClose)),'
        + 'ResponseHandler(ResponseMark,FilePath(PathText)),'
        + 'ResponseRedirect(RedirectMark,FilePath(PathText)),'
        + 'ResponseRedirect(RedirectMark,FilePath(Variable,PathText)))',
    );
    expect(texts(text, 'RedirectMark')).toEqual(['>>', '>>!']);
  });

  test('a handler directly after the headers, on one line', () => {
    expect(shape('GET /x\nAccept: */*\n> {% client.log(1) %}\n')).toBe(
      'Request(RequestLine(Method(ReadMethod),Url(UrlText)),Header(HeaderName,HeaderValue(HeaderValueText)),'
        + 'ResponseHandler(ResponseMark,ScriptBlock(ScriptOpen,ScriptCode,ScriptClose)))',
    );
  });

  test('pre-request handler script and file', () => {
    expect(shape('< {% request.variables.set("a", "1") %}\n< ./pre.js\nGET /x\n')).toBe(
      'PreRequestHandler(PreRequestMark,ScriptBlock(ScriptOpen,ScriptCode,ScriptClose)),'
        + 'PreRequestHandler(PreRequestMark,FilePath(PathText)),'
        + 'Request(RequestLine(Method(ReadMethod),Url(UrlText)))',
    );
  });

  test('response reference after a handler', () => {
    expect(texts('GET /x\n\n> ./check.js\n<> 2026-11-11.200.json\n', 'ResponseReference')).toEqual([
      '<> 2026-11-11.200.json',
    ]);
  });

  test('unexpected text after a handler is marked Invalid', () => {
    expect(texts('GET /x\n\n> ./check.js\nstray text\n', 'Invalid')).toEqual(['stray text']);
  });

  test('a `###` line ends an unclosed script', () => {
    const text = 'GET /a\n\n> {%\n  client.log(1);\n### Next\nGET /b\n';
    expect(texts(text, 'ScriptCode')).toEqual(['\n  client.log(1);\n']);
    expect(texts(text, 'RequestTitle')).toEqual(['Next']);
  });
});

describe('error tolerance', () => {
  const partial = [
    '', '#', '###', 'G', 'GET', 'GET ', 'GET {{', 'GET {{ho', 'GET {{host}', 'POST /x\nContent-Ty',
    'POST /x\nContent-Type:', 'POST /x\n\n{"a": {{', 'POST /x\n\n{"a": ', '> {%', 'GET /x\n\n> {%',
    'GET /x\n\n> {% client.', 'GET /x\n\n>>', '<', '< {%', '@', '@a', '@a =', '# @name', '# @timeout',
    'GET /x\r\nAccept: */*\r\n\r\n{"a": 1}\r\n', '﻿GET /x\n', 'GET /x\n\n\n\n', '\n\n\n',
  ];

  test.each(partial)('%j parses into a tree that spans the text', (text) => {
    const tree = parse(text);
    expect(tree.length).toBe(text.length);
  });

  test('typing never produces outer error nodes for these prefixes', () => {
    const full = '### Login\n# @name login\nPOST {{host}}/auth HTTP/1.1\nContent-Type: application/json\n\n'
      + '{"user": "{{user}}"}\n\n> {%\n  client.global.set("token", response.body.token);\n%}\n';
    for (let end = 0; end <= full.length; end++) {
      expect(errorCount(parse(full.slice(0, end)), false), JSON.stringify(full.slice(0, end))).toBe(0);
    }
  });

  test('a byte order mark is skipped', () => {
    expect(shape('\uFEFF### A\nGET /x\n')).toBe(
      'Block(Separator(SeparatorMark,RequestTitle),Request(RequestLine(Method(ReadMethod),Url(UrlText))))',
    );
  });

  test('an unclosed variable stays text', () => {
    expect(shape('GET {{host/x\n')).toBe('Request(RequestLine(Method(ReadMethod),Url(UrlText)))');
  });
});
