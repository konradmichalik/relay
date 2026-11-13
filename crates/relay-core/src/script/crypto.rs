//! Native side of the `crypto` object in pre-request handlers. The prelude passes bytes as
//! lowercase hex strings, so no binary value crosses into JavaScript.

use base64::Engine as _;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{
    GeneralPurpose, GeneralPurposeConfig, STANDARD, URL_SAFE_NO_PAD,
};
use hmac::{Hmac, KeyInit, Mac};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// Accepts input with or without padding, as `java.util.Base64` decoders do.
const LENIENT: GeneralPurposeConfig =
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
const STANDARD_LENIENT: GeneralPurpose = GeneralPurpose::new(&base64::alphabet::STANDARD, LENIENT);
const URL_SAFE_LENIENT: GeneralPurpose = GeneralPurpose::new(&base64::alphabet::URL_SAFE, LENIENT);

/// Bytes of one `update*`/`with*Secret` argument as hex. `kind` is `text` (`option` is the
/// encoding, empty for UTF-8), `hex`, or `base64` (`option` is `url` for the URL-safe alphabet).
pub(super) fn decode(kind: &str, value: &str, option: &str) -> Result<String, String> {
    let bytes = match kind {
        "text" => encode_text(value, option)?,
        "hex" => from_hex(value)?,
        "base64" => {
            let engine = if option == "url" {
                &URL_SAFE_LENIENT
            } else {
                &STANDARD_LENIENT
            };
            engine
                .decode(value)
                .map_err(|error| format!("invalid Base64: {error}"))?
        }
        _ => return Err(format!("unknown input kind {kind}")),
    };
    Ok(to_hex(&bytes))
}

/// Java's charset names; characters an 8-bit charset cannot hold become `?`, as in Java.
fn encode_text(text: &str, encoding: &str) -> Result<Vec<u8>, String> {
    let name = encoding.to_ascii_uppercase().replace('_', "-");
    let limit = match name.as_str() {
        "" | "UTF-8" | "UTF8" => return Ok(text.as_bytes().to_vec()),
        "ISO-8859-1" | "ISO8859-1" | "LATIN1" => 0xFF,
        "US-ASCII" | "ASCII" => 0x7F,
        _ => return Err(format!("encoding {encoding} is not supported")),
    };
    Ok(text
        .chars()
        .map(|c| {
            u8::try_from(u32::from(c))
                .ok()
                .filter(|&b| u32::from(b) <= limit)
                .unwrap_or(b'?')
        })
        .collect())
}

/// `[hex, base64, base64url]` of the digest, or of the HMAC when `key` is given.
pub(super) fn digest(
    algorithm: &str,
    key: Option<&str>,
    data: &str,
) -> Result<Vec<String>, String> {
    let data = from_hex(data)?;
    let key = key.map(from_hex).transpose()?;
    let bytes = match (algorithm, key) {
        ("md5", None) => Md5::digest(&data).to_vec(),
        ("sha1", None) => Sha1::digest(&data).to_vec(),
        ("sha256", None) => Sha256::digest(&data).to_vec(),
        ("sha384", None) => Sha384::digest(&data).to_vec(),
        ("sha512", None) => Sha512::digest(&data).to_vec(),
        ("md5", Some(key)) => mac::<Hmac<Md5>>(&key, &data),
        ("sha1", Some(key)) => mac::<Hmac<Sha1>>(&key, &data),
        ("sha256", Some(key)) => mac::<Hmac<Sha256>>(&key, &data),
        ("sha384", Some(key)) => mac::<Hmac<Sha384>>(&key, &data),
        ("sha512", Some(key)) => mac::<Hmac<Sha512>>(&key, &data),
        _ => return Err(format!("unknown algorithm {algorithm}")),
    };
    Ok(vec![
        to_hex(&bytes),
        STANDARD.encode(&bytes),
        URL_SAFE_NO_PAD.encode(&bytes),
    ])
}

fn mac<M: Mac + KeyInit>(key: &[u8], data: &[u8]) -> Vec<u8> {
    // HMAC takes keys of any length, so this cannot fail.
    let Ok(mut mac) = <M as KeyInit>::new_from_slice(key) else {
        return Vec::new();
    };
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0F)]));
    }
    out
}

fn from_hex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!(
            "hex length must be divisible by 2, but {} was given",
            text.len()
        ));
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|digits| u8::from_str_radix(digits, 16).ok())
                .ok_or_else(|| "invalid hex digits".to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_rejects_odd_lengths() {
        assert_eq!(decode("hex", "ABcd", ""), Ok("abcd".to_owned()));
        assert!(decode("hex", "abc", "").is_err());
        assert!(decode("hex", "zz", "").is_err());
    }

    #[test]
    fn invalid_hex_error_does_not_echo_the_input() {
        let error = decode("hex", "zzsecretkey0", "").unwrap_err();
        assert!(!error.contains("secretkey"), "{error}");
    }

    #[test]
    fn latin1_replaces_what_it_cannot_hold() {
        assert_eq!(
            decode("text", "\u{e4}\u{20ac}", "ISO-8859-1"),
            Ok("e43f".to_owned())
        );
        assert_eq!(decode("text", "\u{e4}", ""), Ok("c3a4".to_owned()));
        assert!(decode("text", "a", "EBCDIC").is_err());
    }

    #[test]
    fn base64_decodes_with_or_without_padding() {
        assert_eq!(decode("base64", "YWJj", ""), Ok("616263".to_owned()));
        assert_eq!(decode("base64", "-_8", "url"), Ok("fbff".to_owned()));
        assert_eq!(decode("base64", "-_8=", "url"), Ok("fbff".to_owned()));
    }
}
