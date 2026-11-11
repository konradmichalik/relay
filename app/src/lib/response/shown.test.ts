import { describe, expect, it } from 'vitest';
import { displayedPosition, nextPosition, previousPosition } from './shown';
import { errorLook, methodTier, statusLine, statusTone } from './status';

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

  it('puts methods in three tiers', () => {
    expect(methodTier('get')).toBe('read');
    expect(methodTier('PATCH')).toBe('write');
    expect(methodTier('DELETE')).toBe('destroy');
  });

  it('knows the core error kinds', () => {
    expect(errorLook('transport.refused')).toMatchObject({ title: 'response.error.refused', scope: 'transport' });
    expect(errorLook('transport.tls_untrusted').title).toBe('response.error.tlsUntrusted');
    expect(errorLook('transport.io')).toMatchObject({ title: 'response.error.transport', scope: 'transport' });
    expect(errorLook('script.exception').scope).toBe('script');
    expect(errorLook('script.timeout').title).toBe('response.error.scriptTimeout');
    expect(errorLook('resolve.missing_file')).toMatchObject({ title: 'response.error.notSent', scope: 'request' });
  });
});
