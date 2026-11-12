import { describe, expect, it } from 'vitest';
import { displayedPosition, nextPosition, previousPosition } from './shown';
import { suggestedFileName } from './contentType';
import { errorLook, isLocalHost, methodColor, statusLine, statusTone } from './status';

describe('history navigation', () => {
  it('starts at the live response m / m and steps back', () => {
    expect(displayedPosition(null, 7, true)).toBe(7);
    expect(previousPosition(null, 7, true)).toBe(6);
    expect(previousPosition(1, 7, true)).toBeUndefined();
  });

  it('returns to the live response instead of showing the newest entry twice', () => {
    expect(nextPosition(6, 7, true)).toBeNull();
    expect(nextPosition(5, 7, true)).toBe(6);
    expect(nextPosition(null, 7, true)).toBeUndefined();
  });

  it('without a live response, `[` opens the newest entry', () => {
    expect(displayedPosition(null, 3, false)).toBeNull();
    expect(previousPosition(null, 3, false)).toBe(3);
    expect(nextPosition(3, 3, false)).toBeNull();
    expect(nextPosition(2, 3, false)).toBe(3);
  });

  it('hides the counter without history', () => {
    expect(displayedPosition(null, 0, true)).toBeNull();
    expect(previousPosition(null, 0, true)).toBeUndefined();
  });
});

describe('status and errors', () => {
  it('maps status classes to signal tones', () => {
    expect(statusTone(204)).toBe('ok');
    expect(statusTone(302)).toBe('warn');
    expect(statusTone(404)).toBe('risk');
    expect(statusTone(503)).toBe('risk');
    expect(statusLine(401)).toBe('401 Unauthorized');
    expect(statusLine(299)).toBe('299');
  });

  it('gives each common method its own colour', () => {
    expect(['get', 'POST', 'PUT', 'PATCH', 'DELETE'].map(methodColor)).toEqual(['get', 'post', 'put', 'patch', 'delete']);
    expect(['HEAD', 'OPTIONS', 'PROPFIND'].map(methodColor)).toEqual(['other', 'other', 'other']);
  });

  it('knows the core error kinds', () => {
    expect(errorLook({ kind: 'transport.refused' }, 'https://api.example.com/')).toMatchObject({ title: 'response.error.refused', scope: 'transport' });
    expect(errorLook({ kind: 'transport.tls_untrusted' }).title).toBe('response.error.tlsUntrusted');
    expect(errorLook({ kind: 'transport.io' })).toMatchObject({ title: 'response.error.transport', scope: 'transport' });
    expect(errorLook({ kind: 'script.exception' }).scope).toBe('script');
    expect(errorLook({ kind: 'script.timeout' }).title).toBe('response.error.scriptTimeout');
    expect(errorLook({ kind: 'resolve.missing_file' })).toMatchObject({ title: 'response.error.notSent', scope: 'request' });
  });

  it('points local hosts at DDEV and OrbStack', () => {
    expect(errorLook({ kind: 'transport.refused' }, 'http://localhost:8080/').hint).toBe('response.error.refused.localHint');
    expect(errorLook({ kind: 'transport.dns' }, 'https://api.example.com/').hint).toBe('response.error.dns.hint');
    expect(errorLook({ kind: 'transport.timeout', phase: 'tls' }).title).toBe('response.error.timeout.tls');
    expect(errorLook({ kind: 'transport.timeout' }).title).toBe('response.error.timeout');
  });
});

describe('local hosts', () => {
  it.each([
    'localhost',
    'LOCALHOST',
    '127.0.0.1',
    '127.4.5.6',
    '[::1]',
    'app.localhost',
    'shop.test',
    'printer.local',
    'pulse.ddev.site',
    'web.orb.local',
  ])('treats %s as local', (host) => {
    expect(isLocalHost(host)).toBe(true);
  });

  it.each(['example.com', 'ddev.site', 'test', 'mytest.com', '128.0.0.1', '10.0.0.1', '[::2]', 'localhost.example.com'])(
    'treats %s as remote',
    (host) => {
      expect(isLocalHost(host)).toBe(false);
    },
  );
});

describe('suggested file names', () => {
  it.each([
    ['https://a.test/img/cover.png', 'image/png', 'cover.png'],
    ['https://a.test/api/login', 'application/json; charset=utf-8', 'login.json'],
    ['https://a.test/api/login/', 'application/problem+json', 'login.json'],
    ['https://a.test/', 'text/html', 'response.html'],
    ['https://a.test/files/report%20q3.pdf?x=1', 'application/pdf', 'report q3.pdf'],
    ['https://a.test/download', null, 'download.bin'],
    ['https://a.test/feed', 'application/atom+xml', 'feed.xml'],
    ['https://a.test/notes', 'text/plain', 'notes.txt'],
    ['https://a.test/a%2F..%2Fb', 'text/plain', 'a_.._b.txt'],
    ['not a url', 'image/jpeg', 'response.jpg'],
  ])('%s as %s is %s', (url, type, name) => {
    expect(suggestedFileName(url, type)).toBe(name);
  });
});
